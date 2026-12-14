use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use dt_index::Index;
use dt_index::index::WikilinkResolution;

use crate::commands::resolve_note_path;

/// Summary of a single referring note whose wikilinks were updated by `doctrack mv`.
#[derive(Debug, Clone, Serialize)]
pub struct UpdatedBacklinkFile {
    pub note: String,
    pub count: usize,
}

/// Result returned by `doctrack mv`.
#[derive(Debug, Clone, Serialize)]
pub struct MoveReport {
    pub from: String,
    pub to: String,
    pub dry_run: bool,
    pub links_rewritten: usize,
    pub updated_files: Vec<UpdatedBacklinkFile>,
}

/// Move/rename a vault note and rewrite all incoming `[[wikilinks]]`, preserving
/// `#heading`/`#^block` anchors and `|alias` display text.
pub fn move_note(root: &Path, old_arg: &str, new_arg: &str, dry_run: bool) -> Result<MoveReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        bail!("No .doctrack/ vault found at {}", vault_root.display());
    }

    let old_path = resolve_note_path(&vault_root, old_arg);
    if !old_path.exists() {
        bail!("Source note does not exist: {}", old_path.display());
    }

    let new_path = resolve_note_path(&vault_root, new_arg);
    if new_path == old_path {
        bail!("Source and destination are the same note.");
    }
    if new_path.exists() {
        bail!("Destination note already exists: {}", new_path.display());
    }

    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build_vault_only()?;

    let old_rel = old_path
        .strip_prefix(&vault_root)
        .unwrap_or(&old_path)
        .to_string_lossy()
        .replace('\\', "/");
    let new_rel = new_path
        .strip_prefix(&vault_root)
        .unwrap_or(&new_path)
        .to_string_lossy()
        .replace('\\', "/");
    let new_target_no_ext = new_rel
        .strip_suffix(".md")
        .or_else(|| new_rel.strip_suffix(".MD"))
        .unwrap_or(&new_rel)
        .to_string();

    let mut note_paths: Vec<_> = index.vault_notes.iter().map(|e| e.key().clone()).collect();
    note_paths.sort();

    let mut updated_files = Vec::new();
    let mut pending_writes: Vec<(std::path::PathBuf, String)> = Vec::new();
    let mut links_rewritten = 0usize;

    for note_path in note_paths {
        if note_path == old_path {
            continue;
        }
        let raw = std::fs::read_to_string(&note_path)
            .with_context(|| format!("reading {}", note_path.display()))?;
        let (rewritten, count) = rewrite_wikilinks_in_markdown(&raw, |inner| {
            if index.resolve_wikilink(inner) == WikilinkResolution::Resolved(old_path.clone()) {
                Some(replace_wikilink_target(inner, &new_target_no_ext))
            } else {
                None
            }
        });
        if count > 0 {
            links_rewritten += count;
            let rel = note_path
                .strip_prefix(&vault_root)
                .unwrap_or(&note_path)
                .to_string_lossy()
                .replace('\\', "/");
            updated_files.push(UpdatedBacklinkFile { note: rel, count });
            pending_writes.push((note_path, rewritten));
        }
    }

    if !dry_run {
        if let Some(parent) = new_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(&old_path, &new_path)
            .with_context(|| format!("moving {} -> {}", old_path.display(), new_path.display()))?;
        for (path, content) in pending_writes {
            std::fs::write(&path, content)
                .with_context(|| format!("updating backlinks in {}", path.display()))?;
        }
    }

    Ok(MoveReport {
        from: old_rel,
        to: new_rel,
        dry_run,
        links_rewritten,
        updated_files,
    })
}

pub fn format_move(r: &MoveReport) -> String {
    let prefix = if r.dry_run {
        "[dry-run] Would move"
    } else {
        "Moved"
    };
    let mut out = format!(
        "{prefix} `{}` → `{}` ({} wikilink(s) across {} note(s))",
        r.from,
        r.to,
        r.links_rewritten,
        r.updated_files.len()
    );
    for item in &r.updated_files {
        out.push_str(&format!("\n  - `{}` ({} link(s))", item.note, item.count));
    }
    out
}

/// Replace the note path portion of a wikilink while preserving `#anchor` and `|alias`.
fn replace_wikilink_target(inner: &str, new_target: &str) -> String {
    // In a table the alias pipe is escaped (`[[a\|b]]`); keep the backslash
    // with the alias so the rewritten link stays in its cell.
    let (before_alias, alias_part) = match inner.find('|') {
        Some(idx) if inner[..idx].ends_with('\\') => (&inner[..idx - 1], Some(&inner[idx - 1..])),
        Some(idx) => (&inner[..idx], Some(&inner[idx..])),
        None => (inner, None),
    };
    let anchor_part = before_alias.find('#').map(|idx| &before_alias[idx..]);

    let mut out = String::from(new_target);
    if let Some(anchor) = anchor_part {
        out.push_str(anchor);
    }
    if let Some(alias) = alias_part {
        out.push_str(alias);
    }
    out
}

/// Rewrite `[[...]]` spans outside fenced code blocks and inline backticks.
fn rewrite_wikilinks_in_markdown<F>(content: &str, mut rewrite: F) -> (String, usize)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut out = String::with_capacity(content.len());
    let mut in_fence = false;
    let mut changes = 0usize;

    for segment in content.split_inclusive('\n') {
        let (line, nl) = if let Some(stripped) = segment.strip_suffix("\r\n") {
            (stripped, "\r\n")
        } else if let Some(stripped) = segment.strip_suffix('\n') {
            (stripped, "\n")
        } else {
            (segment, "")
        };

        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            out.push_str(line);
            out.push_str(nl);
            continue;
        }

        if in_fence {
            out.push_str(line);
            out.push_str(nl);
            continue;
        }

        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_backtick = false;
        while i < bytes.len() {
            if bytes[i] == b'`' {
                in_backtick = !in_backtick;
                out.push('`');
                i += 1;
                continue;
            }
            if !in_backtick
                && i + 1 < bytes.len()
                && bytes[i] == b'['
                && bytes[i + 1] == b'['
                && let Some(rel_end) = line[i + 2..].find("]]")
            {
                let inner = &line[i + 2..i + 2 + rel_end];
                if let Some(replacement) = rewrite(inner) {
                    out.push_str("[[");
                    out.push_str(&replacement);
                    out.push_str("]]");
                    changes += 1;
                } else {
                    out.push_str(&line[i..i + 2 + rel_end + 2]);
                }
                i += 2 + rel_end + 2;
                continue;
            }
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
        out.push_str(nl);
    }

    (out, changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_alias_and_table_escape() {
        assert_eq!(replace_wikilink_target("old/a|A", "new/a"), "new/a|A");
        assert_eq!(replace_wikilink_target("old/a\\|A", "new/a"), "new/a\\|A");
        assert_eq!(
            replace_wikilink_target("old/a#h\\|A", "new/a"),
            "new/a#h\\|A"
        );
        assert_eq!(replace_wikilink_target("old/a", "new/a"), "new/a");
    }
}
