//! A small project with known answers for the handler tests. The protocol
//! test in `tests/protocol.rs` writes the same files.

use std::path::{Path, PathBuf};

use tower_lsp::lsp_types::*;

use dt_index::Index;

pub const LIB: &str = "pub struct Index;\n\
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

/// Line numbers below are 0-based file lines of `NOTE`.
pub const NOTE: &str = "---\n\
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

pub const OTHER: &str = "---\n\
type: concept\n\
summary: \"Another note.\"\n\
---\n\
# Other\n\
\n\
Mentions `helper` in passing.\n";

pub struct Fixture {
    pub root: PathBuf,
    pub index: Index,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    pub fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "dt-lsp-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let write = |rel: &str, body: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        write("src/lib.rs", LIB);
        write(".doctrack/components/store.md", NOTE);
        write(".doctrack/concepts/other.md", OTHER);
        write(".doctrack/.gitignore", ".cache/\n");
        let root = root.canonicalize().unwrap();
        let index = Index::new(root.clone(), root.join(".doctrack"));
        index.build().unwrap();
        Self { root, index }
    }

    pub fn abs(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn uri(&self, rel: &str) -> Url {
        Url::from_file_path(self.abs(rel)).unwrap()
    }

    pub fn note(&self) -> PathBuf {
        self.abs(".doctrack/components/store.md")
    }

    pub fn pos(&self, rel: &str, line: u32, character: u32) -> TextDocumentPositionParams {
        TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri: self.uri(rel) },
            position: Position::new(line, character),
        }
    }
}

pub fn file_of(loc: &Location) -> String {
    loc.uri
        .to_file_path()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

pub fn rel_of(root: &Path, loc: &Location) -> String {
    loc.uri
        .to_file_path()
        .unwrap()
        .strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}
