//! Runs the real `doctrack-lsp` binary over stdio and checks each phase 2
//! request end to end, the way an editor would send it. The handler tests in
//! `src/` check the answers in detail; this test checks the wiring: framing,
//! capabilities, routing and the `window/showDocument` round trip.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use lsp_types::Url;
use serde_json::{Value, json};

const LIB: &str = "pub struct Index;\n\
impl Index {\n\
    pub fn new() -> Self {\n\
        Index\n\
    }\n\
}\n\
pub struct Cache;\n\
impl Cache {\n\
    pub fn new() -> Self {\n\
        Cache\n\
    }\n\
}\n\
pub fn helper() -> u32 {\n\
    1\n\
}\n\
\n\
pub fn undocumented() {}\n";

const NOTE: &str = "---\n\
type: component\n\
files:\n\
  - src/lib.rs\n\
summary: \"Builds the index.\"\n\
aliases:\n\
  - \"Index Builder\"\n\
---\n\
# Store\n\
\n\
Uses `src/gone.rs` and links [[other]].\n\
\n\
## Key Symbols\n\
\n\
- `Index::new` in `src/lib.rs` makes one.\n\
- `helper` in `src/lib.rs` counts.\n\
- `new` is on two types.\n";

const OTHER: &str = "---\n\
type: concept\n\
summary: \"Another note.\"\n\
---\n\
# Other\n\
\n\
Mentions `helper` in passing.\n";

const WAIT: Duration = Duration::from_secs(30);

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Project {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("dt-lsp-protocol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, body) in [
            ("src/lib.rs", LIB),
            (".doctrack/components/store.md", NOTE),
            (".doctrack/concepts/other.md", OTHER),
            (".doctrack/.gitignore", ".cache/\n"),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        Self(root.canonicalize().unwrap())
    }

    fn uri(&self, rel: &str) -> String {
        Url::from_file_path(self.0.join(rel)).unwrap().to_string()
    }
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    incoming: Receiver<Value>,
    next_id: i64,
    /// Requests the server made, in order.
    server_requests: Vec<Value>,
}

fn read_message(reader: &mut impl BufRead) -> Option<Value> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            length = v.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; length?];
    reader.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

impl Client {
    fn start(root: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_doctrack-lsp"))
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start doctrack-lsp");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Some(msg) = read_message(&mut reader) {
                if tx.send(msg).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            incoming: rx,
            next_id: 0,
            server_requests: Vec::new(),
        }
    }

    fn send(&mut self, msg: Value) {
        let body = serde_json::to_vec(&msg).unwrap();
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
        self.stdin.write_all(&body).unwrap();
        self.stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str, params: Value) {
        let mut msg = json!({"jsonrpc": "2.0", "method": method});
        if !params.is_null() {
            msg["params"] = params;
        }
        self.send(msg);
    }

    /// Sends a request and waits for its response, answering any requests
    /// the server makes in the meantime.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let mut msg = json!({"jsonrpc": "2.0", "id": id, "method": method});
        // tower-lsp refuses `"params": null` on requests that take none.
        if !params.is_null() {
            msg["params"] = params;
        }
        self.send(msg);
        loop {
            let msg = self
                .incoming
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| panic!("no response to {method}"));
            if msg.get("method").is_some() {
                if let Some(server_id) = msg.get("id").cloned() {
                    let result = match msg["method"].as_str() {
                        Some("window/showDocument") => json!({"success": true}),
                        // Pick the first note, as a person would.
                        Some("window/showMessageRequest") => msg["params"]["actions"][0].clone(),
                        _ => Value::Null,
                    };
                    self.server_requests.push(msg);
                    self.send(json!({"jsonrpc": "2.0", "id": server_id, "result": result}));
                }
                continue;
            }
            if msg["id"] == json!(id) {
                assert!(msg.get("error").is_none(), "{method} failed: {msg}");
                return msg["result"].clone();
            }
        }
    }
}

fn pos(uri: &str, line: u32, character: u32) -> Value {
    json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}})
}

#[test]
fn an_editor_session_reaches_every_phase_2_feature() {
    let project = Project::new();
    let mut client = Client::start(&project.0);
    let lib = project.uri("src/lib.rs");
    let store = project.uri(".doctrack/components/store.md");
    let root = Url::from_file_path(&project.0).unwrap().to_string();

    let init = client.request(
        "initialize",
        json!({
            "processId": null,
            "rootUri": root,
            "workspaceFolders": [{"uri": root, "name": "fixture"}],
            "capabilities": {"window": {"showDocument": {"support": true}}},
        }),
    );
    let caps = &init["capabilities"];
    for key in [
        "hoverProvider",
        "definitionProvider",
        "referencesProvider",
        "codeLensProvider",
        "documentLinkProvider",
        "workspaceSymbolProvider",
        "executeCommandProvider",
    ] {
        assert!(!caps[key].is_null(), "missing capability {key}: {caps}");
    }
    let commands = caps["executeCommandProvider"]["commands"].to_string();
    assert!(commands.contains("doctrack.openNotes"), "{commands}");
    assert!(commands.contains("doctrack.openInObsidian"), "{commands}");
    client.notify("initialized", json!({}));

    // Hover on `helper`'s name lists the notes compactly; inside its body returns null.
    let hover = client.request("textDocument/hover", pos(&lib, 12, 8));
    let text = hover["contents"].to_string();
    assert!(text.contains("Store"), "{text}");
    assert!(!text.contains("###"), "{text}");
    let body_hover = client.request("textDocument/hover", pos(&lib, 13, 0));
    assert!(body_hover.is_null(), "{body_hover}");

    // Definition from the note's `helper` ref lands on the function.
    let def = client.request("textDocument/definition", pos(&store, 15, 4));
    let def = def.as_array().cloned().unwrap_or_else(|| vec![def]);
    assert_eq!(def[0]["uri"], json!(lib));
    assert_eq!(def[0]["range"]["start"]["line"], json!(12));

    // References from code reach both notes.
    let refs = client.request(
        "textDocument/references",
        json!({
            "textDocument": {"uri": lib},
            "position": {"line": 12, "character": 8},
            "context": {"includeDeclaration": false},
        }),
    );
    let refs = refs.as_array().unwrap();
    assert_eq!(refs.len(), 2, "{refs:?}");

    // Code lenses include the top-of-file lens and `helper`'s symbol lens.
    let lenses = client.request(
        "textDocument/codeLens",
        json!({"textDocument": {"uri": lib}}),
    );
    let lenses = lenses.as_array().unwrap();
    let file_lens = lenses
        .iter()
        .find(|l| l["range"]["start"]["line"] == json!(0))
        .expect("file lens on line 0");
    assert_eq!(file_lens["command"]["title"], json!("2 file notes"));
    let helper = lenses
        .iter()
        .find(|l| l["range"]["start"]["line"] == json!(12))
        .expect("lens on helper")
        .clone();
    assert_eq!(helper["command"]["title"], json!("2 notes"));
    assert_eq!(helper["command"]["command"], json!("doctrack.openNotes"));

    // Document links in the note point at the code.
    let links = client.request(
        "textDocument/documentLink",
        json!({"textDocument": {"uri": store}}),
    );
    let links = links.to_string();
    assert!(links.contains("lib.rs#L13"), "{links}");

    // Workspace symbols find a note by its alias.
    let symbols = client.request("workspace/symbol", json!({"query": "Index Builder"}));
    assert!(symbols.to_string().contains("store.md"), "{symbols}");

    // Running the lens command asks which of the two notes to open, then
    // opens the one picked.
    let opened = client.request(
        "workspace/executeCommand",
        json!({
            "command": "doctrack.openNotes",
            "arguments": helper["command"]["arguments"],
        }),
    );
    assert_eq!(opened, json!(true));
    let asked = client
        .server_requests
        .iter()
        .find(|m| m["method"] == json!("window/showMessageRequest"))
        .expect("server asked which note to open");
    assert_eq!(
        asked["params"]["actions"].as_array().unwrap().len(),
        2,
        "{asked}"
    );
    let shown = client
        .server_requests
        .iter()
        .find(|m| m["method"] == json!("window/showDocument"))
        .expect("server asked the editor to show a document");
    assert!(
        shown["params"]["uri"]
            .as_str()
            .unwrap()
            .contains(".doctrack/"),
        "{shown}"
    );

    client.request("shutdown", Value::Null);
    client.notify("exit", Value::Null);
    // tower-lsp ends the session when the editor closes the pipe after
    // `exit`, which is what editors do.
    drop(client.stdin);
    let mut status = None;
    let mut child = client.child;
    for _ in 0..100 {
        status = child.try_wait().unwrap();
        if status.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if status.is_none() {
        let _ = child.kill();
        panic!("doctrack-lsp did not exit after the editor closed the pipe");
    }
    assert!(status.unwrap().success(), "{status:?}");
}
