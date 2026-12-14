//! Merge conflicts that doctrack keeps instead of git conflict markers.
//!
//! When the merge driver can't settle part of a note, it writes a conflict
//! block into the note and a ledger entry under `.doctrack/.conflicts/`. The
//! block keeps both versions in the note as a readable callout, so the note
//! still parses and the index, the language server and the next agent can use
//! it. The ledger entry keeps the base, both sides and the commits until an
//! agent or a person resolves the conflict.
//!
//! A block looks like this:
//!
//! ```text
//! <!-- doctrack:conflict id=c1a2b3c4 part="section:Details" -->
//! > [!warning] Merge conflict in "Details" (c1a2b3c4)
//! > Both branches changed this part and doctrack can't tell which is right. Run `doctrack resolve --list` to settle it.
//! >
//! > **Ours: main @ 1a2b3c4**
//! >
//! > > Text from our side.
//! >
//! > **Theirs: feature @ 5d6e7f8**
//! >
//! > > Text from their side.
//! <!-- /doctrack:conflict id=c1a2b3c4 -->
//! ```
//!
//! [`parse_conflict_blocks`] reads a block back into both sides exactly as
//! [`render_conflict_block`] wrote them.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::vault::for_each_unfenced_line;

/// Version of the ledger entry format.
pub const LEDGER_SCHEMA: u32 = 1;

/// Name of the ledger directory inside the vault.
pub const LEDGER_DIR: &str = ".conflicts";

/// Text shown in place of a side that removed the part.
pub const REMOVED_SIDE: &str = "_(removed on this side)_";

const OPEN_PREFIX: &str = "<!-- doctrack:conflict ";
const CLOSE_PREFIX: &str = "<!-- /doctrack:conflict ";

/// One side of a conflict: who wrote it and the text it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ConflictSide {
    /// Branch name or other label, such as `main` or `theirs`.
    pub label: String,
    /// Commit the side came from, when git named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The side's text for this part. Empty when the side removed it.
    pub text: String,
}

impl ConflictSide {
    /// `main @ 1a2b3c4`, or the bare label when there is no commit.
    pub fn display_label(&self) -> String {
        match &self.commit {
            Some(c) => format!("{} @ {}", self.label, short_commit(c)),
            None => self.label.clone(),
        }
    }
}

/// A note left open to defer a conflict, with the day it was written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deferral {
    pub date: String,
    pub note: String,
}

/// One unresolved conflict, as stored in `.doctrack/.conflicts/<id>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub id: String,
    /// Note path relative to the vault root, with `/` separators.
    pub note: String,
    /// Which part of the note: `field:<key>`, `section:<heading>`,
    /// `row:<heading>:<key>`, `preamble` or `note`.
    pub part: String,
    /// The rule that sent it here, such as `prose`, `row`, `add-add`,
    /// `generated` or `malformed-frontmatter`.
    pub rule: String,
    /// When the merge driver wrote the entry, as an RFC 3339 timestamp.
    pub created: String,
    /// The part's text in the merge base, or `None` when the base had no
    /// such part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub ours: ConflictSide,
    pub theirs: ConflictSide,
    /// `open` until an agent flags it, then `flagged`.
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub deferrals: Vec<Deferral>,
    /// Why doctrack couldn't settle it, in one plain sentence.
    #[serde(default)]
    pub reason: String,
}

fn default_schema() -> u32 {
    LEDGER_SCHEMA
}

fn default_status() -> String {
    "open".to_string()
}

/// A conflict block found in a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictBlock {
    pub id: String,
    pub part: String,
    /// 1-based line of the opening comment.
    pub start_line: usize,
    /// 1-based line of the closing comment.
    pub end_line: usize,
    pub ours_label: String,
    pub ours_text: String,
    pub theirs_label: String,
    pub theirs_text: String,
}

/// Stable id for a conflict: `c` and 8 hex digits of a SHA-256 over the
/// note, the part and both sides. The same conflict always gets the same id,
/// so re-running a merge doesn't add duplicate ledger entries.
pub fn conflict_id(note: &str, part: &str, ours: &str, theirs: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for piece in [note, part, ours, theirs] {
        h.update(piece.as_bytes());
        h.update([0u8]);
    }
    let digest = h.finalize();
    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("c{hex}")
}

/// Short human name for a part, used in the callout title.
pub fn part_title(part: &str) -> String {
    if let Some(field) = part.strip_prefix("field:") {
        format!("the `{field}` field")
    } else if let Some(heading) = part.strip_prefix("section:") {
        format!("\"{heading}\"")
    } else if let Some(rest) = part.strip_prefix("row:") {
        match rest.rsplit_once(':') {
            Some((heading, key)) if !heading.is_empty() => {
                format!("the `{key}` row of \"{heading}\"")
            }
            Some((_, key)) => format!("the `{key}` row"),
            None => format!("the `{rest}` row"),
        }
    } else if part == "preamble" {
        "the text before the first heading".to_string()
    } else {
        "this note".to_string()
    }
}

/// Render a conflict block. The result ends with a newline.
pub fn render_conflict_block(
    id: &str,
    part: &str,
    ours: &ConflictSide,
    theirs: &ConflictSide,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{OPEN_PREFIX}id={id} part=\"{}\" -->\n",
        escape_attr(part)
    ));
    out.push_str(&format!(
        "> [!warning] Merge conflict in {} ({id})\n",
        part_title(part)
    ));
    out.push_str("> Both branches changed this part and doctrack can't tell which is right. Run `doctrack resolve --list` to settle it.\n");
    out.push_str(">\n");
    push_side(&mut out, "Ours", ours);
    out.push_str(">\n");
    push_side(&mut out, "Theirs", theirs);
    out.push_str(&format!("{CLOSE_PREFIX}id={id} -->\n"));
    out
}

fn push_side(out: &mut String, which: &str, side: &ConflictSide) {
    out.push_str(&format!("> **{which}: {}**\n", side.display_label()));
    out.push_str(">\n");
    if side.text.is_empty() {
        out.push_str(&format!("> {REMOVED_SIDE}\n"));
        return;
    }
    for line in side.text.trim_end_matches('\n').split('\n') {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            out.push_str("> >\n");
        } else {
            out.push_str("> > ");
            out.push_str(line);
            out.push('\n');
        }
    }
}

/// Find every conflict block in a note, outside fenced code.
pub fn parse_conflict_blocks(content: &str) -> Vec<ConflictBlock> {
    #[derive(PartialEq)]
    enum Side {
        None,
        Ours,
        Theirs,
    }
    struct Open {
        id: String,
        part: String,
        start: usize,
        side: Side,
        ours_label: String,
        theirs_label: String,
        ours: Vec<String>,
        theirs: Vec<String>,
    }

    let mut blocks = Vec::new();
    let mut open: Option<Open> = None;
    for_each_unfenced_line(content, |line, _, n, fenced| {
        if fenced && open.is_none() {
            return;
        }
        let t = line.trim_end();
        if let Some(rest) = t.strip_prefix(OPEN_PREFIX)
            && let Some(attrs) = rest.strip_suffix("-->")
        {
            let id = attr(attrs, "id").unwrap_or_default();
            let part = attr(attrs, "part").unwrap_or_default();
            open = Some(Open {
                id,
                part,
                start: n,
                side: Side::None,
                ours_label: String::new(),
                theirs_label: String::new(),
                ours: Vec::new(),
                theirs: Vec::new(),
            });
            return;
        }
        let Some(cur) = open.as_mut() else {
            return;
        };
        if let Some(rest) = t.strip_prefix(CLOSE_PREFIX) {
            let attrs = rest.strip_suffix("-->").unwrap_or(rest);
            if attr(attrs, "id").as_deref() == Some(cur.id.as_str()) {
                let done = open.take().expect("open block");
                blocks.push(ConflictBlock {
                    id: done.id,
                    part: done.part,
                    start_line: done.start,
                    end_line: n,
                    ours_label: done.ours_label,
                    ours_text: join_side(&done.ours),
                    theirs_label: done.theirs_label,
                    theirs_text: join_side(&done.theirs),
                });
            }
            return;
        }
        if let Some(label) = t
            .strip_prefix("> **Ours: ")
            .and_then(|r| r.strip_suffix("**"))
        {
            cur.side = Side::Ours;
            cur.ours_label = label.to_string();
            return;
        }
        if let Some(label) = t
            .strip_prefix("> **Theirs: ")
            .and_then(|r| r.strip_suffix("**"))
        {
            cur.side = Side::Theirs;
            cur.theirs_label = label.to_string();
            return;
        }
        let content_line = if t == "> >" {
            Some(String::new())
        } else {
            line.strip_prefix("> > ").map(|s| s.to_string())
        };
        if let Some(text) = content_line {
            match cur.side {
                Side::Ours => cur.ours.push(text),
                Side::Theirs => cur.theirs.push(text),
                Side::None => {}
            }
        }
    });
    blocks
}

fn join_side(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;")
}

fn unescape_attr(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&amp;", "&")
}

/// Read `name=value` or `name="value"` from a comment's attributes.
fn attr(attrs: &str, name: &str) -> Option<String> {
    let mut rest = attrs.trim();
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let key = key.trim();
        let (value, tail) = if let Some(quoted) = after.strip_prefix('"') {
            let end = quoted.find('"')?;
            (unescape_attr(&quoted[..end]), &quoted[end + 1..])
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (after[..end].to_string(), &after[end..])
        };
        if key == name {
            return Some(value);
        }
        rest = tail.trim_start();
    }
    None
}

fn short_commit(c: &str) -> &str {
    &c[..c.len().min(7)]
}

/// `<vault>/.conflicts`.
pub fn ledger_dir(vault_root: &Path) -> PathBuf {
    vault_root.join(LEDGER_DIR)
}

/// Write an entry as `<vault>/.conflicts/<id>.json`, creating the directory.
pub fn write_ledger_entry(vault_root: &Path, entry: &LedgerEntry) -> Result<PathBuf> {
    let dir = ledger_dir(vault_root);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(format!("{}.json", entry.id));
    let mut json = serde_json::to_string_pretty(entry)?;
    json.push('\n');
    fs::write(&path, json).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// Read every ledger entry, sorted by note then id. Files that don't parse
/// are returned as errors next to their path, so a caller can report them
/// without losing the rest.
pub fn read_ledger(vault_root: &Path) -> Vec<(PathBuf, Result<LedgerEntry>)> {
    let dir = ledger_dir(vault_root);
    let Ok(read) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, Result<LedgerEntry>)> = read
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let parsed = fs::read_to_string(&p)
                .map_err(anyhow::Error::from)
                .and_then(|s| serde_json::from_str::<LedgerEntry>(&s).map_err(Into::into));
            (p, parsed)
        })
        .collect();
    out.sort_by(|a, b| {
        let key = |e: &(PathBuf, Result<LedgerEntry>)| match &e.1 {
            Ok(entry) => (entry.note.clone(), entry.id.clone()),
            Err(_) => (String::new(), e.0.display().to_string()),
        };
        key(a).cmp(&key(b))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(label: &str, commit: Option<&str>, text: &str) -> ConflictSide {
        ConflictSide {
            label: label.into(),
            commit: commit.map(Into::into),
            text: text.into(),
        }
    }

    #[test]
    fn block_round_trips_both_sides() {
        let ours = side(
            "main",
            Some("1a2b3c4d5e"),
            "First line.\n\n- a `x` bullet\n```rust\nfn x() {}\n```\n",
        );
        let theirs = side("feature", None, "Their text with \"quotes\".\n");
        let id = conflict_id(
            "components/a.md",
            "section:Details",
            &ours.text,
            &theirs.text,
        );
        let block = render_conflict_block(&id, "section:Details \"x\"", &ours, &theirs);
        assert!(block.contains("**Ours: main @ 1a2b3c4**"));
        let note = format!("# Note\n\nIntro.\n\n{block}\nAfter.\n");
        let parsed = parse_conflict_blocks(&note);
        assert_eq!(parsed.len(), 1);
        let b = &parsed[0];
        assert_eq!(b.id, id);
        assert_eq!(b.part, "section:Details \"x\"");
        assert_eq!(b.ours_text, ours.text);
        assert_eq!(b.theirs_text, theirs.text);
        assert_eq!(b.ours_label, "main @ 1a2b3c4");
        assert_eq!(b.start_line, 5);
        // A rendered block holds no git conflict markers.
        assert!(crate::vault::conflict_marker_lines(&note).is_empty());
    }

    #[test]
    fn removed_side_round_trips_as_empty() {
        let ours = side("main", None, "");
        let theirs = side("feature", None, "Kept.\n");
        let block = render_conflict_block("c00000001", "section:Old", &ours, &theirs);
        assert!(block.contains(REMOVED_SIDE));
        let parsed = parse_conflict_blocks(&block);
        assert_eq!(parsed[0].ours_text, "");
        assert_eq!(parsed[0].theirs_text, "Kept.\n");
    }

    #[test]
    fn blocks_inside_fences_are_examples() {
        let block = render_conflict_block(
            "c00000002",
            "note",
            &side("a", None, "x\n"),
            &side("b", None, "y\n"),
        );
        let note = format!("```markdown\n{block}```\n");
        assert!(parse_conflict_blocks(&note).is_empty());
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        let a = conflict_id("n.md", "field:summary", "x", "y");
        assert_eq!(a, conflict_id("n.md", "field:summary", "x", "y"));
        assert_ne!(a, conflict_id("n.md", "field:summary", "y", "x"));
        assert_eq!(a.len(), 9);
        assert!(a.starts_with('c'));
    }

    #[test]
    fn ledger_round_trips_and_tolerates_bad_files() {
        let dir = std::env::temp_dir().join(format!("dt-ledger-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let entry = LedgerEntry {
            schema: LEDGER_SCHEMA,
            id: "c12345678".into(),
            note: "features/a.md".into(),
            part: "field:summary".into(),
            rule: "prose".into(),
            created: "2026-12-13T12:00:00Z".into(),
            base: Some("old\n".into()),
            ours: side("main", Some("abc"), "one\n"),
            theirs: side("feature", Some("def"), "two\n"),
            status: "open".into(),
            attempts: 0,
            deferrals: Vec::new(),
            reason: "Both branches rewrote the summary.".into(),
        };
        write_ledger_entry(&dir, &entry).unwrap();
        fs::write(ledger_dir(&dir).join("broken.json"), "{").unwrap();
        // Older entries without the optional fields still load.
        fs::write(
            ledger_dir(&dir).join("c0000000a.json"),
            r#"{"id":"c0000000a","note":"a.md","part":"note","rule":"prose","created":"x","ours":{"label":"o","text":""},"theirs":{"label":"t","text":""}}"#,
        )
        .unwrap();
        let read = read_ledger(&dir);
        assert_eq!(read.len(), 3);
        let ok: Vec<_> = read.iter().filter_map(|(_, r)| r.as_ref().ok()).collect();
        assert_eq!(ok.len(), 2);
        assert!(ok.contains(&&entry));
        let minimal = ok.iter().find(|e| e.id == "c0000000a").unwrap();
        assert_eq!(minimal.status, "open");
        assert_eq!(minimal.schema, LEDGER_SCHEMA);
        let _ = fs::remove_dir_all(&dir);
    }
}
