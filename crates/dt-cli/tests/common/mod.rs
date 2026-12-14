//! Shared helpers for the real-git vault merge tests.
#![allow(dead_code)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub use dt_index::conflict::{LedgerEntry, parse_conflict_blocks, read_ledger};
use dt_index::vault::conflict_marker_lines;

pub struct Repo {
    pub root: PathBuf,
    pub path: OsString,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = fs::remove_dir_all(self.data_dir());
    }
}

pub const BASE_NOTE: &str = "---\ntype: feature\ndoctrack_version: \"4.0.0\"\nsummary: Signs people in with a password.\nfiles:\n  - src/a.rs\n  - src/b.rs\nlast_updated: \"2026-12-01\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Auth\n\n## Overview\n\nBase overview.\n\n## Details\n\nBase details.\n\n- `login` checks the password\n\n## Key Symbols\n\n| Symbol | File | Purpose |\n|---|---|---|\n| `login` | src/a.rs | Checks the password |\n| `logout` | src/a.rs | Clears the session |\n";

impl Repo {
    pub fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "doctrack-git-fixture-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let mut data = root.file_name().unwrap().to_os_string();
        data.push("-data");
        let _ = fs::remove_dir_all(root.with_file_name(data));
        fs::create_dir_all(&root).unwrap();
        let bin_dir = PathBuf::from(env!("CARGO_BIN_EXE_doctrack"))
            .parent()
            .unwrap()
            .to_path_buf();
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![bin_dir];
        paths.extend(std::env::split_paths(&old));
        let repo = Repo {
            root,
            path: std::env::join_paths(paths).unwrap(),
        };
        repo.ok(&["init", "-q", "-b", "main"]);
        repo.ok(&["config", "user.name", "Doctrack Test"]);
        repo.ok(&["config", "user.email", "test@doctrack.local"]);
        for f in ["src/a.rs", "src/b.rs", "src/c.rs", "src/x.rs"] {
            repo.write(f, "pub fn f() {}\n");
        }
        repo.write(".doctrack/features/auth.md", BASE_NOTE);
        // As `doctrack init` writes it: validate builds the symbol cache.
        repo.write(".doctrack/.gitignore", ".cache/\n");
        let hooks = repo.doctrack(&["setup-hooks", "git"]);
        assert!(hooks.status.success(), "{}", text(&hooks.stderr));
        repo.commit("base");
        repo
    }

    pub fn cmd(&self, program: &str, args: &[&str]) -> Output {
        Command::new(program)
            .args(args)
            .current_dir(&self.root)
            .env("PATH", &self.path)
            .env("DOCTRACK_ROOT", &self.root)
            .env("DOCTRACK_NO_UPDATE_CHECK", "1")
            .env("DOCTRACK_DATA_DIR", self.data_dir())
            .output()
            .unwrap()
    }

    /// doctrack's data folder for this repo, so a personal vault or the
    /// user's own config never leaks into a test.
    pub fn data_dir(&self) -> PathBuf {
        let mut name = self.root.file_name().unwrap().to_os_string();
        name.push("-data");
        self.root.with_file_name(name)
    }

    pub fn git(&self, args: &[&str]) -> Output {
        self.cmd("git", args)
    }

    pub fn ok(&self, args: &[&str]) -> Output {
        let out = self.git(args);
        assert!(
            out.status.success(),
            "git {args:?} failed:\n{}\n{}",
            text(&out.stdout),
            text(&out.stderr)
        );
        out
    }

    pub fn doctrack(&self, args: &[&str]) -> Output {
        self.cmd(env!("CARGO_BIN_EXE_doctrack"), args)
    }

    /// Run doctrack with the clock fixed at `now` (RFC 3339).
    pub fn doctrack_at(&self, now: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_doctrack"))
            .args(args)
            .current_dir(&self.root)
            .env("PATH", &self.path)
            .env("DOCTRACK_ROOT", &self.root)
            .env("DOCTRACK_NO_UPDATE_CHECK", "1")
            .env("DOCTRACK_DATA_DIR", self.data_dir())
            .env("DOCTRACK_NOW", now)
            .output()
            .unwrap()
    }

    pub fn write(&self, rel: &str, contents: &str) {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, contents).unwrap();
    }

    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap()
    }

    pub fn edit(&self, rel: &str, from: &str, to: &str) {
        let s = self.read(rel);
        assert!(s.contains(from), "`{from}` not in {rel}");
        self.write(rel, &s.replacen(from, to, 1));
    }

    pub fn commit(&self, msg: &str) {
        self.ok(&["add", "-A"]);
        self.ok(&["commit", "-q", "-m", msg]);
    }

    /// Change `feature`, then `main`, and merge `feature` into `main`.
    pub fn merge(&self, theirs: impl Fn(&Repo), ours: impl Fn(&Repo)) -> Output {
        self.ok(&["checkout", "-q", "-b", "feature"]);
        theirs(self);
        self.commit("theirs");
        self.ok(&["checkout", "-q", "main"]);
        ours(self);
        self.commit("ours");
        self.git(&["merge", "--no-edit", "feature"])
    }

    pub fn ledger(&self) -> Vec<LedgerEntry> {
        read_ledger(&self.root.join(".doctrack"))
            .into_iter()
            .map(|(p, r)| r.unwrap_or_else(|e| panic!("{}: {e}", p.display())))
            .collect()
    }

    pub fn assert_no_markers(&self) {
        for entry in walk(&self.root.join(".doctrack")) {
            if entry.extension().is_some_and(|x| x == "md") {
                let s = fs::read_to_string(&entry).unwrap();
                assert!(
                    conflict_marker_lines(&s).is_empty(),
                    "markers in {}:\n{s}",
                    entry.display()
                );
            }
        }
    }

    /// Every block in the note has a ledger entry with the same id and part.
    pub fn assert_blocks_have_entries(&self, rel: &str) -> usize {
        let note = self.read(rel);
        let blocks = parse_conflict_blocks(&note);
        let ledger = self.ledger();
        for b in &blocks {
            let e = ledger
                .iter()
                .find(|e| e.id == b.id)
                .unwrap_or_else(|| panic!("no ledger entry for {}", b.id));
            assert_eq!(e.part, b.part);
            assert_eq!(e.ours.text, b.ours_text);
            assert_eq!(e.theirs.text, b.theirs_text);
            assert_eq!(e.ours.label, "main");
            assert_eq!(e.theirs.label, "feature");
            assert!(e.ours.commit.is_some() && e.theirs.commit.is_some());
        }
        blocks.len()
    }
}

pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

pub fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

pub const NOTE: &str = ".doctrack/features/auth.md";

pub fn assert_merged(out: &Output) {
    assert!(
        out.status.success(),
        "merge failed:\n{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}
