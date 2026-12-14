//! `doctrack nav [PATH]`: what the vault's code references resolve to.
//!
//! With a note path it lists that note's references and their targets. With
//! a code file it lists the file's symbols that notes point at. With no path
//! it prints counts for the whole vault; `--json` then also includes every
//! note's references and every file's symbols, the same data as
//! `.doctrack/.cache/nav-v1.json`, which the run rewrites.

use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;

use dt_index::Index;
use dt_index::nav::{self, FileSymbol, NavCache, NavRef, NavSummary, RefStatus};

/// What `doctrack nav` reports.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NavReport {
    /// The whole vault.
    Vault {
        summary: NavSummary,
        cache_path: String,
        #[serde(flatten)]
        cache: NavCache,
    },
    /// One note's references.
    Note { note: String, refs: Vec<NavRef> },
    /// The symbols in one code file that notes point at.
    File {
        file: String,
        symbols: Vec<FileSymbol>,
    },
}

/// Build the index, rewrite the navigation cache, and report on `path`.
pub fn nav(root: &Path, path: Option<&str>) -> Result<NavReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        bail!("no vault at {}", vault_root.display());
    }
    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;
    let cache = NavCache::build(&index);

    let Some(path) = path else {
        return Ok(NavReport::Vault {
            summary: nav::summarize(&index),
            cache_path: nav::nav_path(&vault_root).display().to_string(),
            cache,
        });
    };
    let path = path.replace('\\', "/");
    let as_note = note_key(root, &vault_root, &path);
    if let Some(key) = as_note {
        let refs = cache.notes.get(&key).cloned().unwrap_or_default();
        if refs.is_empty() && !vault_root.join(&key).is_file() {
            bail!("no note at {key}");
        }
        return Ok(NavReport::Note { note: key, refs });
    }
    let rel = path.trim_start_matches("./").to_string();
    if !root.join(&rel).is_file() {
        bail!("no note or code file at {path}");
    }
    let symbols = cache.files.get(&rel).cloned().unwrap_or_default();
    Ok(NavReport::File { file: rel, symbols })
}

/// The vault-relative key for `path` when it names a note.
fn note_key(root: &Path, vault_root: &Path, path: &str) -> Option<String> {
    if !path.ends_with(".md") {
        return None;
    }
    let abs = root.join(path);
    if let Ok(rel) = abs.strip_prefix(vault_root) {
        return Some(rel.to_string_lossy().replace('\\', "/"));
    }
    if vault_root.join(path).is_file() {
        return Some(path.to_string());
    }
    None
}

fn status_word(s: RefStatus) -> &'static str {
    match s {
        RefStatus::Resolved => "ok",
        RefStatus::Ambiguous => "ambiguous",
        RefStatus::Missing => "missing",
        RefStatus::Moved => "moved",
        RefStatus::Stale => "stale",
    }
}

fn pct(rate: Option<f64>) -> String {
    rate.map(|r| format!("{:.0}%", r * 100.0))
        .unwrap_or_else(|| "n/a".to_string())
}

/// Plain text for a terminal. Lines print 1-based.
pub fn format_nav(report: &NavReport) -> String {
    let mut out = String::new();
    match report {
        NavReport::Vault {
            summary: s,
            cache_path,
            ..
        } => {
            out.push_str(&format!(
                "{} code references in {} notes: {} resolved, {} ambiguous, {} missing, {} moved, {} stale\n",
                s.refs, s.notes, s.resolved, s.ambiguous, s.missing, s.moved, s.stale
            ));
            out.push_str(&format!(
                "Key Symbols entries naming one symbol: {} of {} ({})\n",
                s.key_symbols_unique,
                s.key_symbols,
                pct(s.key_symbol_rate())
            ));
            out.push_str(&format!(
                "Component notes with a resolved code reference: {} of {} ({})\n",
                s.components_with_refs,
                s.components,
                pct(s.component_ref_rate())
            ));
            out.push_str(&format!("Wrote {cache_path}"));
        }
        NavReport::Note { note, refs } => {
            if refs.is_empty() {
                out.push_str(&format!("{note}: no code references"));
            }
            for r in refs {
                let where_to = match r.status {
                    RefStatus::Ambiguous => format!(
                        "{} candidates: {}",
                        r.targets.len(),
                        r.targets
                            .iter()
                            .map(|t| format!("{}:{}", t.file, t.line + 1))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    _ => r
                        .target
                        .as_ref()
                        .map(|t| format!("{}:{}", t.file, t.line + 1))
                        .unwrap_or_default(),
                };
                out.push_str(&format!(
                    "{note}:{}  `{}`  {}  {}\n",
                    r.span.line + 1,
                    r.text,
                    status_word(r.status),
                    where_to
                ));
            }
        }
        NavReport::File { file, symbols } => {
            if symbols.is_empty() {
                out.push_str(&format!("{file}: no notes point at its symbols"));
            }
            for s in symbols {
                let name = match &s.parent {
                    Some(p) => format!("{p}.{}", s.name),
                    None => s.name.clone(),
                };
                let notes = s
                    .notes
                    .iter()
                    .map(|n| format!("{}:{}", n.path, n.line + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!("{file}:{}  {name}  {notes}\n", s.line + 1));
            }
        }
    }
    out.trim_end().to_string()
}

/// What [`pair_key_symbols`] changed.
#[derive(Debug, Default, Clone, Serialize)]
pub struct PairReport {
    /// Key Symbols bullets given a path.
    pub bullets: usize,
    /// Notes those bullets are in.
    pub notes: usize,
}

/// Give each bare name under a Key Symbols heading its path, as in
/// `` `name` in `src/file.rs` ``, when the name has exactly one definition
/// among the note's `files:`. Only list items that open with the name are
/// changed; table rows and prose are left alone.
pub fn pair_key_symbols(root: &Path, dry_run: bool) -> Result<PairReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    let mut report = PairReport::default();
    if !vault_root.exists() {
        return Ok(report);
    }
    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;
    if index.code_symbols.is_empty() {
        return Ok(report);
    }
    let mut paths: Vec<std::path::PathBuf> =
        index.vault_notes.iter().map(|e| e.key().clone()).collect();
    paths.sort();
    for path in paths {
        let Some(note) = index.vault_notes.get(&path).map(|n| n.value().clone()) else {
            continue;
        };
        let own = nav::own_files(&index, &note);
        if own.is_empty() {
            continue;
        }
        // (line, utf-16 column after the closing backtick, path to add)
        let mut edits: Vec<(u32, u32, String)> = Vec::new();
        for r in &note.refs {
            if !r.key_symbols || r.paired_file().is_some() {
                continue;
            }
            let Some((name, None)) = r.symbol() else {
                continue;
            };
            // One name per bullet: a bullet that lists several names is
            // left for a person to split.
            let names_on_line = note
                .refs
                .iter()
                .filter(|o| o.span.line == r.span.line && o.symbol().is_some())
                .count();
            if names_on_line != 1 {
                continue;
            }
            let homes: Vec<&std::path::PathBuf> = own
                .iter()
                .filter(|f| !nav::symbols_named(&index, f, name, None).is_empty())
                .collect();
            let [home] = homes.as_slice() else { continue };
            let rel = home
                .strip_prefix(&index.root)
                .unwrap_or(home)
                .to_string_lossy()
                .replace('\\', "/");
            edits.push((r.span.line, r.span.end + 1, rel));
        }
        if edits.is_empty() {
            continue;
        }
        let raw = std::fs::read_to_string(&path)?;
        let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
        let mut changed = 0usize;
        for (line, col, rel) in edits.iter().rev() {
            let Some(text) = lines.get_mut(*line as usize) else {
                continue;
            };
            let Some(at) = byte_at_utf16(text, *col) else {
                continue;
            };
            if !opens_bullet(&text[..at]) {
                continue;
            }
            text.insert_str(at, &format!(" in `{rel}`"));
            changed += 1;
        }
        if changed == 0 {
            continue;
        }
        report.bullets += changed;
        report.notes += 1;
        if !dry_run {
            let mut next = lines.join("\n");
            if raw.ends_with('\n') {
                next.push('\n');
            }
            std::fs::write(&path, next)?;
        }
    }
    Ok(report)
}

/// True when `head` is a list marker and one backtick span and nothing else,
/// as in `` - `name` ``.
fn opens_bullet(head: &str) -> bool {
    let t = head.trim_start();
    let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)) else {
        return false;
    };
    let rest = rest.trim_start();
    rest.len() >= 3
        && rest.starts_with('`')
        && rest.ends_with('`')
        && !rest[1..rest.len() - 1].contains('`')
}

/// The byte offset of a UTF-16 column in `line`.
fn byte_at_utf16(line: &str, col: u32) -> Option<usize> {
    let mut units = 0u32;
    for (i, c) in line.char_indices() {
        if units == col {
            return Some(i);
        }
        units += c.len_utf16() as u32;
    }
    (units == col).then_some(line.len())
}
