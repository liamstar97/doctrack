//! `doctrack nav`, the symbol checks in `validate`, and the Key Symbols
//! rewrite in `migrate --vault-only`.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "doctrack-nav-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".doctrack/components")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/shape.rs"),
            "pub struct Shape;\n\nimpl Shape {\n    pub fn area(&self) -> u32 { 0 }\n}\n\npub fn draw() {}\n",
        )
        .unwrap();
        fs::write(
            root.join("src/other.rs"),
            "pub fn draw() {}\npub fn moved_here() {}\n",
        )
        .unwrap();
        Self(root)
    }

    fn note(&self, rel: &str, body: &str) {
        fs::write(self.0.join(".doctrack").join(rel), body).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.0.join(".doctrack").join(rel)).unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_doctrack"))
            .args(args)
            .current_dir(&self.0)
            .env("DOCTRACK_ROOT", &self.0)
            .env("DOCTRACK_NO_UPDATE_CHECK", "1")
            .output()
            .unwrap()
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

const NOTE: &str = "---\ntitle: Shape\ntype: component\nsummary: \"Draws shapes.\"\nfiles:\n  - src/shape.rs\n---\n\n# Shape\n\n## Key Symbols\n\n- `area` in `src/shape.rs`\n- `moved_here` in `src/shape.rs`\n- `nowhere` in `src/shape.rs`\n- `draw` draws it\n";

#[test]
fn nav_reports_a_note_a_file_and_the_vault() {
    let f = Fixture::new("report");
    f.note("components/shape.md", NOTE);

    let out = f.run(&["--json", "nav", ".doctrack/components/shape.md"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["kind"], "note");
    let refs = v["refs"].as_array().unwrap();
    let area = refs.iter().find(|r| r["text"] == "area").unwrap();
    assert_eq!(area["status"], "resolved");
    assert_eq!(area["target"]["file"], "src/shape.rs");
    assert_eq!(area["target"]["line"], 3);
    assert_eq!(area["target"]["parent"], "Shape");
    assert_eq!(area["confidence"], "exact");

    let out = f.run(&["--json", "nav", "src/shape.rs"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["kind"], "file");
    let names: Vec<&str> = v["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"area") && names.contains(&"draw"),
        "{names:?}"
    );

    let out = f.run(&["--json", "nav"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["kind"], "vault");
    assert_eq!(v["version"], 1);
    assert_eq!(v["summary"]["missing"], 1);
    assert_eq!(v["summary"]["moved"], 1);
    assert_eq!(v["summary"]["key_symbols"], 4);
    assert_eq!(v["summary"]["key_symbols_unique"], 2);
    assert_eq!(v["summary"]["components_with_refs"], 1);
    assert!(f.0.join(".doctrack/.cache/nav-v1.json").is_file());

    let text = stdout(&f.run(&["nav", ".doctrack/components/shape.md"]));
    assert!(
        text.contains("`moved_here`  moved  src/other.rs:2"),
        "{text}"
    );
}

#[test]
fn validate_warns_on_paired_names_and_hints_on_ambiguous_ones() {
    let f = Fixture::new("validate");
    f.note(
        "components/shape.md",
        &NOTE.replace(
            "files:\n  - src/shape.rs\n",
            "files:\n  - src/shape.rs\n  - src/other.rs\n",
        ),
    );

    let out = f.run(&["--json", "validate", "--all", "--strict"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let issues = v["results"][0]["issues"].as_array().unwrap();
    let kinds: Vec<&str> = issues.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"paired_name_missing"), "{kinds:?}");
    assert!(kinds.contains(&"paired_name_moved"), "{kinds:?}");
    assert!(kinds.contains(&"key_symbol_ambiguous"), "{kinds:?}");
    let moved = issues
        .iter()
        .find(|i| i["kind"] == "paired_name_moved")
        .unwrap();
    assert!(moved["message"].as_str().unwrap().contains("src/other.rs"));
    assert_eq!(moved["range"]["line"], 14);
    assert_eq!(moved["range"]["start"], 3);
    // Warnings fail --strict; the hint alone would not.
    assert!(!out.status.success());

    // Without --strict the hint is not shown.
    let out = f.run(&["--json", "validate", "--all"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["hint_count"], 0);
    assert!(
        !stdout(&out).contains("key_symbol_ambiguous"),
        "hints show only with --strict"
    );
    assert!(out.status.success());
}

#[test]
fn a_hint_alone_does_not_fail_strict() {
    let f = Fixture::new("hint");
    f.note(
        "components/both.md",
        "---\ntitle: Both\ntype: component\nsummary: \"Both files.\"\ntags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\nfiles:\n  - src/shape.rs\n  - src/other.rs\n---\n\n# Both\n\n## Key Symbols\n\n- `draw` draws\n",
    );
    let out = f.run(&["validate", "--all", "--strict"]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(
        stdout(&out).contains("[hint] AMBIGUOUS SYMBOL"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn migrate_adds_the_path_to_bare_key_symbols() {
    let f = Fixture::new("migrate");
    f.note(
        "components/shape.md",
        "---\ntitle: Shape\ntype: component\nsummary: \"Draws shapes.\"\nfiles:\n  - src/shape.rs\n---\n\n# Shape\n\nProse names `area` and stays.\n\n## Key Symbols\n\n- `area` works out the size\n- `draw`, `Shape` are listed together\n- `nothing` is not defined\n\n| Symbol | Role |\n|---|---|\n| `draw` | drawing |\n",
    );
    let out = f.run(&["migrate", "--vault-only"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = f.read("components/shape.md");
    assert!(
        text.contains("- `area` in `src/shape.rs` works out the size"),
        "{text}"
    );
    assert!(text.contains("Prose names `area` and stays."), "{text}");
    assert!(
        text.contains("- `draw`, `Shape` are listed together"),
        "{text}"
    );
    assert!(text.contains("- `nothing` is not defined"), "{text}");
    assert!(text.contains("| `draw` | drawing |"), "{text}");

    // Running again changes nothing.
    f.run(&["migrate", "--vault-only"]);
    assert_eq!(f.read("components/shape.md"), text);
}
