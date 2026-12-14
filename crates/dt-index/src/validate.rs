use std::path::Path;

use serde::Serialize;

use crate::index::{Index, WikilinkResolution};

/// Severity of a validation finding on a vault note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Error,
    Warning,
    /// Advice that never fails a run. `doctrack validate` shows hints only
    /// with `--strict`.
    Hint,
}

/// Machine-readable category for a validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    StaleFileRef,
    AmbiguousFileRef,
    StaleLineRef,
    BrokenWikilink,
    AmbiguousWikilink,
    MissingTagCategory,
    StrayTag,
    MermaidWikilink,
    MermaidHexColor,
    /// A Mermaid node marked `class ... internal-link;` whose label names no note.
    MermaidDeadLink,
    /// An `aliases` entry that matches another note's alias, title or file name.
    AliasCollision,
    /// A File Registry row names a feature or component that has no note.
    MissingRegistryNote,
    /// A `summary` property longer than `SUMMARY_MAX_WORDS` words. doctrack
    /// never cuts a summary to fit, so a long one is a note to rewrite.
    LongSummary,
    /// A bullet over `shape::BULLET_MAX_WORDS` words.
    LongBullet,
    /// A list over `shape::LIST_MAX_ITEMS` items.
    LongList,
    /// A wikilink in a table row whose `|alias` pipe is not escaped, so the
    /// table splits the link across two cells.
    TableLinkPipe,
    /// A `generated: true` note whose body no longer matches its
    /// `generated_hash`, or that has no hash to check.
    GeneratedEdited,
    /// A git conflict marker (`<<<<<<<`, `=======`, `|||||||`, `>>>>>>>`)
    /// left in the note outside fenced code. Always an error: a note with
    /// markers in its frontmatter no longer parses, and one with markers in
    /// its body holds two versions with nothing to say which is right.
    ConflictMarker,
    /// A conflict block the merge driver wrote, still open. Only a warning:
    /// the block keeps both versions, so the note stays usable until an agent
    /// resolves it with `doctrack resolve`.
    OpenConflict,
    /// A merge conflict that is 14 days old or has 3 attempts and needs a person to decide.
    NeedsDecision,
    /// Two notes of the same type that list exactly the same files, which
    /// usually means two branches each wrote a note for the same code.
    DuplicateNote,
    /// A pair (`` `name` in `path` ``) whose name is not defined in that file.
    PairedNameMissing,
    /// A pair whose name is no longer in that file but is defined in exactly
    /// one other file. The message names the new path.
    PairedNameMoved,
    /// A bare name under Key Symbols that more than one definition matches.
    /// A hint: adding the path makes the entry name one symbol.
    KeySymbolAmbiguous,
}

/// The most words a `summary` should have. Rule 28 of the writing rules calls
/// a sentence over 40 words too long, and a summary is one sentence.
pub const SUMMARY_MAX_WORDS: usize = 40;

/// Single validation issue discovered in a vault note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationIssue {
    pub severity: IssueSeverity,
    pub kind: IssueKind,
    pub message: String,
    /// Where in the note the problem sits, when doctrack knows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<crate::refs::Span>,
}

/// Validation report for a single vault note.
#[derive(Debug, Clone, Serialize)]
pub struct NoteValidation {
    pub note: String,
    pub issues: Vec<ValidationIssue>,
    pub resolved_file_refs: usize,
    /// File references that name no tracked file but are not stale: globs and
    /// placeholders, gitignored paths, or refs in a superseded note.
    pub unchecked_file_refs: usize,
    pub wikilinks: usize,
}

impl NoteValidation {
    /// True if any issue is an `Error`.
    pub fn has_errors(&self) -> bool {
        self.issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error)
    }

    /// True if any issue (`Error` or `Warning`) is present.
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty()
    }
}

/// The note's text with every conflict block's lines removed, or `None`
/// when the note has no conflict blocks (or can't be read).
fn text_outside_blocks(
    note_path: &Path,
    blocks: &[crate::conflict::ConflictBlock],
) -> Option<String> {
    if blocks.is_empty() {
        return None;
    }
    let content = std::fs::read_to_string(note_path).ok()?;
    let kept: Vec<&str> = content
        .lines()
        .enumerate()
        .filter(|(i, _)| {
            let line = i + 1;
            !blocks
                .iter()
                .any(|b| line >= b.start_line && line <= b.end_line)
        })
        .map(|(_, l)| l)
        .collect();
    Some(kept.join("\n"))
}

/// True when a file reference appears only inside conflict blocks: the note
/// has blocks and the path doesn't appear anywhere outside them.
fn only_in_conflict(path: &Path, outside_blocks: Option<&str>) -> bool {
    let Some(outside) = outside_blocks else {
        return false;
    };
    let needle = path.to_string_lossy().replace('\\', "/");
    !outside.contains(needle.as_str())
}

/// Where in the note a file path is first written, for a diagnostic range.
fn file_ref_range(refs: &[crate::refs::NoteRef], path: &Path) -> Option<crate::refs::Span> {
    let want = path.to_string_lossy().replace('\\', "/");
    refs.iter()
        .find(|r| match &r.target {
            crate::refs::RefTarget::File { path, .. } => *path == want,
            crate::refs::RefTarget::Symbol { file, .. } => file.as_deref() == Some(want.as_str()),
        })
        .map(|r| match &r.target {
            crate::refs::RefTarget::Symbol {
                file_span: Some(span),
                ..
            } => *span,
            _ => r.span,
        })
}

/// Keep links between notes and code honest. Runs only on a full index, since
/// a vault-only build has no symbols to check names against.
fn check_symbol_refs(
    index: &Index,
    note: &crate::vault::VaultNote,
    issues: &mut Vec<ValidationIssue>,
) {
    use crate::nav::{RefStatus, resolve_ref};
    if index.code_symbols.is_empty() || crate::index::is_historical(note) {
        return;
    }
    for r in &note.refs {
        let Some((name, parent)) = r.symbol() else {
            continue;
        };
        let shown = match parent {
            Some(p) => format!("{p}::{name}"),
            None => name.to_string(),
        };
        match (r.paired_file(), resolve_ref(index, note, r)) {
            (Some(file), Some(n)) if n.status == RefStatus::Missing => {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::PairedNameMissing,
                    message: format!("MISSING SYMBOL: `{shown}` is not defined in `{file}`"),
                    range: Some(r.span),
                });
            }
            (Some(file), Some(n)) if n.status == RefStatus::Moved => {
                let to = n.target.map(|t| t.file).unwrap_or_default();
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::PairedNameMoved,
                    message: format!(
                        "MOVED SYMBOL: `{shown}` is not in `{file}` but is defined in `{to}`; use `{to}`"
                    ),
                    range: Some(r.span),
                });
            }
            (None, Some(n))
                if r.key_symbols && parent.is_none() && n.status == RefStatus::Ambiguous =>
            {
                let files: Vec<String> = n.targets.iter().map(|t| t.file.clone()).collect();
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Hint,
                    kind: IssueKind::KeySymbolAmbiguous,
                    message: format!(
                        "AMBIGUOUS SYMBOL: Key Symbols entry `{name}` matches {} definitions ({}); add its path, as in `{name}` in `{}`",
                        files.len(),
                        files.join(", "),
                        files.first().cloned().unwrap_or_default()
                    ),
                    range: Some(r.span),
                });
            }
            _ => {}
        }
    }
}

/// Validate a single note against the index (file refs, wikilinks, tags, Mermaid hygiene).
pub fn validate_note(index: &Index, note_path: &Path) -> Option<NoteValidation> {
    let vault_note = index.vault_notes.get(note_path)?;
    let rel_note = note_path
        .strip_prefix(&index.vault_root)
        .unwrap_or(note_path)
        .to_string_lossy()
        .replace('\\', "/");

    let mut issues = Vec::new();
    check_conflict_markers(&vault_note.conflict_markers, &mut issues);
    check_conflict_blocks(&vault_note.conflict_blocks, &mut issues);
    check_duplicate_note(index, note_path, &vault_note, &mut issues);
    let mut resolved_file_refs = 0usize;
    let mut unchecked_file_refs = 0usize;
    let outside_blocks = text_outside_blocks(note_path, &vault_note.conflict_blocks);

    let range_of = |path: &Path| file_ref_range(&vault_note.refs, path);
    for file_ref in &vault_note.file_refs {
        let paths = index.resolve_file_ref(file_ref);
        if paths.is_empty() && index.unchecked_ref(&vault_note, file_ref).is_some() {
            unchecked_file_refs += 1;
        } else if paths.is_empty() && only_in_conflict(&file_ref.path, outside_blocks.as_deref()) {
            // One side of an open conflict names a file the other side
            // deleted. The open conflict already warns; the file is checked
            // again once the conflict is resolved.
            unchecked_file_refs += 1;
        } else if paths.is_empty() {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Error,
                kind: IssueKind::StaleFileRef,
                message: format!("STALE: `{}` not found in project", file_ref.path.display()),
                range: range_of(&file_ref.path),
            });
        } else if paths.len() > 1 {
            let locations: Vec<_> = paths
                .iter()
                .map(|p| {
                    p.strip_prefix(&index.root)
                        .unwrap_or(p)
                        .display()
                        .to_string()
                })
                .collect();
            issues.push(ValidationIssue {
                severity: IssueSeverity::Warning,
                kind: IssueKind::AmbiguousFileRef,
                message: format!(
                    "AMBIGUOUS: `{}` resolves to {} files ({})",
                    file_ref.path.display(),
                    paths.len(),
                    locations.join(", ")
                ),
                range: range_of(&file_ref.path),
            });
        } else {
            resolved_file_refs += 1;
            if let Some(line) = file_ref.line
                && let Ok(content) = std::fs::read_to_string(&paths[0])
            {
                let line_count = content.lines().count() as u32;
                if line > line_count {
                    issues.push(ValidationIssue {
                        severity: IssueSeverity::Error,
                        kind: IssueKind::StaleLineRef,
                        message: format!(
                            "STALE LINE: `{}:{}` — file only has {} lines",
                            file_ref.path.display(),
                            line,
                            line_count
                        ),
                        range: range_of(&file_ref.path),
                    });
                }
            }
        }
    }

    let property_of = |link: &str| {
        vault_note
            .property_links
            .iter()
            .find(|(_, t)| t == link)
            .map(|(k, _)| format!(" (in property `{k}`)"))
            .unwrap_or_default()
    };
    for link in &vault_note.wikilinks {
        match index.resolve_wikilink(link) {
            WikilinkResolution::Resolved(_) => {}
            WikilinkResolution::Ambiguous(paths) => {
                let candidates: Vec<_> = paths
                    .iter()
                    .map(|p| {
                        p.strip_prefix(&index.vault_root)
                            .unwrap_or(p)
                            .display()
                            .to_string()
                    })
                    .collect();
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::AmbiguousWikilink,
                    message: format!(
                        "AMBIGUOUS WIKILINK: [[{link}]]{} resolves to {} notes ({})",
                        property_of(link),
                        paths.len(),
                        candidates.join(", ")
                    ),
                    range: None,
                });
            }
            WikilinkResolution::Broken => {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Error,
                    kind: IssueKind::BrokenWikilink,
                    message: format!("BROKEN WIKILINK: [[{link}]]{}", property_of(link)),
                    range: None,
                });
            }
        }
    }

    check_symbol_refs(index, &vault_note, &mut issues);
    check_tags(&vault_note.frontmatter.tags, &mut issues);
    check_mermaid(&vault_note.body, &mut issues);
    check_mermaid_links(index, &vault_note.body, &mut issues);
    check_registry(index, &vault_note.body, &mut issues);
    check_table_links(&vault_note.body, &mut issues);
    if vault_note.frontmatter.generated {
        // A generated note's prose is the generator's to fix, so the writing
        // and shape checks skip it. What matters is that nobody edited it by
        // hand.
        check_generated(&vault_note.frontmatter, &vault_note.body, &mut issues);
    } else {
        check_summary(vault_note.frontmatter.summary.as_deref(), &mut issues);
        check_shape(&vault_note.body, &mut issues);
    }
    check_aliases(
        index,
        note_path,
        &vault_note.frontmatter.aliases,
        &mut issues,
    );

    Some(NoteValidation {
        note: rel_note,
        issues,
        resolved_file_refs,
        unchecked_file_refs,
        wikilinks: vault_note.wikilinks.len(),
    })
}

/// Error once per note that still holds git conflict markers.
fn check_conflict_markers(lines: &[usize], issues: &mut Vec<ValidationIssue>) {
    let Some(first) = lines.first() else { return };
    let where_ = match lines.len() {
        1 => format!("line {first}"),
        n => format!("{n} lines, first at line {first}"),
    };
    issues.push(ValidationIssue {
        severity: IssueSeverity::Error,
        kind: IssueKind::ConflictMarker,
        message: format!(
            "CONFLICT MARKERS: git conflict markers left in the note ({where_}). Settle the conflict and remove every marker before committing: frontmatter with markers no longer parses, and the index can't tell which version is right"
        ),
        range: None,
    });
}

/// Warn once per open conflict block.
fn check_conflict_blocks(
    blocks: &[crate::conflict::ConflictBlock],
    issues: &mut Vec<ValidationIssue>,
) {
    for block in blocks {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::OpenConflict,
            message: format!(
                "OPEN CONFLICT: {} ({}) at line {} still holds both versions from a merge. Run `doctrack resolve --list` to settle it",
                block.id,
                crate::conflict::part_title(&block.part),
                block.start_line
            ),
            range: None,
        });
    }
}

/// Warn when another note of the same type lists exactly the same files.
/// Notes with a single file are skipped: two features that share one file
/// are common and say nothing about duplication.
fn check_duplicate_note(
    index: &Index,
    note_path: &Path,
    note: &crate::vault::VaultNote,
    issues: &mut Vec<ValidationIssue>,
) {
    let mut files: Vec<&str> = note.frontmatter.files.iter().map(String::as_str).collect();
    files.sort_unstable();
    files.dedup();
    if files.len() < 2 {
        return;
    }
    let mut twins: Vec<String> = index
        .vault_notes
        .iter()
        .filter(|e| e.key() != note_path && e.value().note_type == note.note_type)
        .filter(|e| {
            let mut other: Vec<&str> = e
                .value()
                .frontmatter
                .files
                .iter()
                .map(String::as_str)
                .collect();
            other.sort_unstable();
            other.dedup();
            other == files
        })
        .map(|e| {
            e.key()
                .strip_prefix(&index.vault_root)
                .unwrap_or(e.key())
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    if twins.is_empty() {
        return;
    }
    twins.sort();
    issues.push(ValidationIssue {
        severity: IssueSeverity::Warning,
        kind: IssueKind::DuplicateNote,
        message: format!(
            "DUPLICATE NOTE: {} also covers exactly these files. Merge the notes into one and keep the other name in `aliases` so links still work",
            twins.join(", ")
        ),
        range: None,
    });
}

/// Warn on each table-row wikilink whose alias pipe is not escaped.
fn check_table_links(body: &str, issues: &mut Vec<ValidationIssue>) {
    for (line, link) in crate::vault::unescaped_table_links(body) {
        let fixed = link.replacen('|', "\\|", 1);
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::TableLinkPipe,
            message: format!(
                "UNESCAPED TABLE LINK: body line {line} `{link}`: the `|` ends the table cell, so the link breaks. Write `{fixed}` (`doctrack migrate --vault-only` fixes it)"
            ),
            range: None,
        });
    }
}

/// Warn when a generated note's body no longer matches `generated_hash`.
fn check_generated(fm: &crate::vault::Frontmatter, body: &str, issues: &mut Vec<ValidationIssue>) {
    let message = match fm.generated_hash.as_deref().map(str::trim) {
        None | Some("") => "GENERATED NOTE WITHOUT HASH: `generated: true` but no `generated_hash`, so hand edits can't be caught. Have the generator write it, or run `doctrack migrate --vault-only` to record the current body".to_string(),
        Some(h) if h == crate::vault::generated_body_hash(body) => return,
        Some(_) => "HAND-EDITED GENERATED NOTE: the body no longer matches `generated_hash`. Regenerate the note, or remove `generated: true` and `generated_hash` to keep the edits".to_string(),
    };
    issues.push(ValidationIssue {
        severity: IssueSeverity::Warning,
        kind: IssueKind::GeneratedEdited,
        message,
        range: None,
    });
}

/// Warn when the `summary` property runs past `SUMMARY_MAX_WORDS` words.
fn check_summary(summary: Option<&str>, issues: &mut Vec<ValidationIssue>) {
    let words = summary.map_or(0, |s| s.split_whitespace().count());
    if words > SUMMARY_MAX_WORDS {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::LongSummary,
            message: format!(
                "LONG SUMMARY: {words} words; rewrite it as one sentence of {SUMMARY_MAX_WORDS} words or fewer"
            ),
            range: None,
        });
    }
}

/// Warn once per note about bullets and lists too long to skim.
fn check_shape(body: &str, issues: &mut Vec<ValidationIssue>) {
    use crate::shape::{BULLET_MAX_WORDS, LIST_MAX_ITEMS, scan};
    let shape = scan(body);
    if let Some((line, words)) = shape.long_bullets.first() {
        let more = match shape.long_bullets.len() {
            1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::LongBullet,
            message: format!(
                "LONG BULLET: a {words}-word bullet at body line {line}{more}; keep bullets to {BULLET_MAX_WORDS} words, and move detail into a table or a collapsed `> [!info]-` callout"
            ),
            range: None,
        });
    }
    if let Some((line, items)) = shape.long_lists.first() {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::LongList,
            message: format!(
                "LONG LIST: {items} items from body line {line}; past {LIST_MAX_ITEMS}, use a table or split it under headings"
            ),
            range: None,
        });
    }
}

/// The feature and component names that a File Registry table assigns to
/// source files, with how many rows name each.
///
/// A registry table is a Markdown table whose header has a file column
/// (`Source File`, `File`, `Path` or `Source`) and a `Feature` or `Component`
/// column. Cells may be plain names or wikilinks. Returned as
/// `(column, name, rows)` in first-seen order, column being `feature` or
/// `component`.
pub fn registry_names(body: &str) -> Vec<(&'static str, String, usize)> {
    let mut out: Vec<(&'static str, String, usize)> = Vec::new();
    let mut columns: Option<(Option<usize>, Option<usize>)> = None;
    let mut in_fence = false;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            columns = None;
            continue;
        }
        if in_fence {
            continue;
        }
        if !trimmed.starts_with('|') {
            columns = None;
            continue;
        }
        let cells = split_table_row(trimmed);
        if cells
            .iter()
            .all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
        {
            continue; // separator row
        }
        let Some((feature_col, component_col)) = columns else {
            // First row of a table: its header.
            let find = |name: &str| {
                cells
                    .iter()
                    .position(|c| c.trim().eq_ignore_ascii_case(name))
            };
            let f = find("feature");
            let c = find("component");
            let has_file_col = ["source file", "file", "path", "source"]
                .iter()
                .any(|n| find(n).is_some());
            columns = if has_file_col && (f.is_some() || c.is_some()) {
                Some((f, c))
            } else {
                Some((None, None))
            };
            continue;
        };
        for (kind, col) in [("feature", feature_col), ("component", component_col)] {
            let Some(col) = col else { continue };
            let Some(cell) = cells.get(col) else { continue };
            let Some(name) = registry_cell_name(cell) else {
                continue;
            };
            match out.iter_mut().find(|(k, n, _)| *k == kind && *n == name) {
                Some(entry) => entry.2 += 1,
                None => out.push((kind, name, 1)),
            }
        }
    }
    out
}

fn split_table_row(row: &str) -> Vec<String> {
    let inner = row.trim().trim_start_matches('|').trim_end_matches('|');
    // A `|` inside a wikilink (`[[a|b]]`) is an alias separator, not a cell break.
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    let chars: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '[' && chars.get(i + 1) == Some(&'[') {
            depth += 1;
            cur.push_str("[[");
            i += 2;
            continue;
        }
        if c == ']' && chars.get(i + 1) == Some(&']') && depth > 0 {
            depth -= 1;
            cur.push_str("]]");
            i += 2;
            continue;
        }
        if c == '|' && depth == 0 {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else if c == '\\' && chars.get(i + 1) == Some(&'|') {
            cur.push('|');
            i += 2;
            continue;
        } else {
            cur.push(c);
        }
        i += 1;
    }
    cells.push(cur.trim().to_string());
    cells
}

/// The note name a registry cell refers to, or `None` for an empty or
/// placeholder cell.
fn registry_cell_name(cell: &str) -> Option<String> {
    let mut name = cell.trim().trim_matches('`').trim().to_string();
    if let Some(inner) = name.strip_prefix("[[").and_then(|n| n.strip_suffix("]]")) {
        name = inner.split('|').next().unwrap_or("").trim().to_string();
    }
    let name = name.split('#').next().unwrap_or("").trim().to_string();
    if name.is_empty()
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "-" | "—" | "–" | "n/a" | "none" | "tbd"
        )
        || name.contains(' ')
    {
        return None;
    }
    Some(name)
}

/// The registry names in `body` that resolve to no note, as
/// `(column, name, rows)`.
pub fn missing_registry_names(index: &Index, body: &str) -> Vec<(&'static str, String, usize)> {
    registry_names(body)
        .into_iter()
        .filter(|(kind, name, _)| {
            let folder = if *kind == "feature" {
                "features"
            } else {
                "components"
            };
            matches!(index.resolve_wikilink(name), WikilinkResolution::Broken)
                && matches!(
                    index.resolve_wikilink(&format!("{folder}/{name}")),
                    WikilinkResolution::Broken
                )
        })
        .collect()
}

/// Flag File Registry rows that assign a file to a feature or component with
/// no note. Without this, a registry row can name a component that was never
/// written and the vault still validates clean.
fn check_registry(index: &Index, body: &str, issues: &mut Vec<ValidationIssue>) {
    for (kind, name, rows) in missing_registry_names(index, body) {
        let plural = if rows == 1 {
            "row assigns"
        } else {
            "rows assign"
        };
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MissingRegistryNote,
            message: format!(
                "REGISTRY: {rows} {plural} files to {kind} `{name}`, which has no note"
            ),
            range: None,
        });
    }
}

/// Validate every note currently indexed in the vault, sorted by vault-relative path.
pub fn validate_vault(index: &Index) -> Vec<NoteValidation> {
    let mut paths: Vec<_> = index
        .vault_notes
        .iter()
        .map(|entry| entry.key().clone())
        .collect();
    paths.sort();

    paths
        .iter()
        .filter_map(|p| validate_note(index, p))
        .collect()
}

fn check_tags(tags: &[String], issues: &mut Vec<ValidationIssue>) {
    let mut has_type = false;
    let mut has_status = false;
    let mut has_audience = false;

    for tag in tags {
        if !tag.starts_with("doctrack/") {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Warning,
                kind: IssueKind::StrayTag,
                message: format!("STRAY TAG: `{tag}` is outside the `doctrack/` taxonomy"),
                range: None,
            });
            continue;
        }

        if tag.starts_with("doctrack/type/") {
            has_type = true;
        } else if tag.starts_with("doctrack/status/") {
            has_status = true;
        } else if let Some(audience) = tag.strip_prefix("doctrack/audience/") {
            // Accept v4 `agent` and legacy `claude`, plus `human`.
            if matches!(audience, "agent" | "claude" | "human") {
                has_audience = true;
            } else if audience == "machine" {
                // Never part of the taxonomy. Audience says who reads a note;
                // `generated: true` says a tool writes it.
                has_audience = true;
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::StrayTag,
                    message: "STRAY TAG: `doctrack/audience/machine` is not an audience. Use `doctrack/audience/agent`, and `generated: true` if a tool writes the note (`doctrack migrate --vault-only` does both)".to_string(),
                    range: None,
                });
            } else {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::StrayTag,
                    message: format!(
                        "STRAY TAG: `{tag}`: expected doctrack/audience/{{agent|human}}"
                    ),
                    range: None,
                });
            }
        }
    }

    let mut missing = Vec::new();
    if !has_type {
        missing.push("type");
    }
    if !has_status {
        missing.push("status");
    }
    if !has_audience {
        missing.push("audience");
    }
    if !missing.is_empty() {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MissingTagCategory,
            message: format!(
                "MISSING TAXONOMY: missing `doctrack/` tag categories: {}",
                missing.join(", ")
            ),
            range: None,
        });
    }
}

fn check_mermaid(body: &str, issues: &mut Vec<ValidationIssue>) {
    let mut in_mermaid = false;
    let mut has_wikilink = false;
    let mut has_hex_color = false;

    for line in body.lines() {
        let trimmed = line.trim();
        if !in_mermaid {
            if trimmed.starts_with("```mermaid") {
                in_mermaid = true;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            in_mermaid = false;
            continue;
        }

        if line.contains("[[") && line.contains("]]") {
            has_wikilink = true;
        }
        if contains_hex_color(line) {
            has_hex_color = true;
        }
    }

    if has_wikilink {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MermaidWikilink,
            message: "MERMAID WIKILINK: `[[...]]` inside Mermaid block — use `class Node internal-link;` instead".to_string(),
            range: None,
        });
    }

    if has_hex_color {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MermaidHexColor,
            message: "MERMAID HEX COLOR: `#hex` color inside Mermaid block creates spurious Obsidian tags".to_string(),
            range: None,
        });
    }
}

fn contains_hex_color(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let prev_is_alnum = i > 0 && bytes[i - 1].is_ascii_alphanumeric();
            if !prev_is_alnum {
                let mut len = 0usize;
                while i + 1 + len < bytes.len() && bytes[i + 1 + len].is_ascii_hexdigit() {
                    len += 1;
                }
                let next_is_alnum = i + 1 + len < bytes.len()
                    && (bytes[i + 1 + len].is_ascii_alphanumeric() || bytes[i + 1 + len] == b'_');
                if matches!(len, 3 | 4 | 6 | 8) && !next_is_alnum {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

/// Obsidian turns a Mermaid node into a link when the node carries the
/// `internal-link` class: it links to the node's label, or to its ID when the
/// node has no label. Flag the ones whose target is no note in the vault, since
/// those render as clickable boxes that go nowhere.
fn check_mermaid_links(index: &Index, body: &str, issues: &mut Vec<ValidationIssue>) {
    let mut dead: Vec<String> = Vec::new();
    for block in mermaid_blocks(body) {
        for target in mermaid_link_targets(&block) {
            if matches!(index.resolve_wikilink(&target), WikilinkResolution::Broken)
                && !dead.contains(&target)
            {
                dead.push(target);
            }
        }
    }
    for target in dead {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MermaidDeadLink,
            message: format!(
                "MERMAID DEAD LINK: diagram node `{target}` is marked `internal-link` but no note matches it — use the note's path or title as the label, or drop the class"
            ),
            range: None,
        });
    }
}

fn mermaid_blocks(body: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in body.lines() {
        let trimmed = line.trim();
        match current.as_mut() {
            None if trimmed.starts_with("```mermaid") => current = Some(String::new()),
            None => {}
            Some(_) if trimmed.starts_with("```") => blocks.extend(current.take()),
            Some(buf) => {
                buf.push_str(line);
                buf.push('\n');
            }
        }
    }
    blocks
}

/// Link targets of every `internal-link` node in one Mermaid block.
pub fn mermaid_link_targets(block: &str) -> Vec<String> {
    let mut linked_ids: Vec<String> = Vec::new();
    for line in block.lines() {
        for stmt in line.split(';') {
            let mut words = stmt.split_whitespace();
            if words.next() != Some("class") {
                continue;
            }
            let (Some(ids), Some(classes)) = (words.next(), words.next()) else {
                continue;
            };
            if classes.split(',').any(|c| c == "internal-link") {
                linked_ids.extend(ids.split(',').map(|s| s.trim().to_string()));
            }
        }
    }
    if linked_ids.is_empty() {
        return Vec::new();
    }
    let labels = mermaid_node_labels(block);
    linked_ids
        .into_iter()
        .filter(|id| !id.is_empty())
        .map(|id| {
            labels
                .iter()
                .find(|(nid, _)| *nid == id)
                .map(|(_, label)| label.clone())
                .unwrap_or(id)
        })
        .collect()
}

fn is_id_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// `(node id, label)` for every node shape found in a Mermaid block, e.g.
/// `A[Label]`, `B("Label")`, `C{Label}`, `D([Label])`, `E[[Label]]`.
fn mermaid_node_labels(block: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in block.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("%%")
            || trimmed.starts_with("class ")
            || trimmed.starts_with("classDef ")
        {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if !is_id_char(chars[i]) || (i > 0 && is_id_char(chars[i - 1])) {
                i += 1;
                continue;
            }
            let start = i;
            while i < chars.len() && is_id_char(chars[i]) {
                i += 1;
            }
            let mut id: String = chars[start..i].iter().collect();
            // `A-->B` style edges glue arrows onto IDs; keep only the part before them.
            if let Some(pos) = id.find("--")
                && pos > 0
            {
                i = start + id[..pos].chars().count();
                id.truncate(pos);
            }
            if id.is_empty()
                || id.starts_with('-')
                || i >= chars.len()
                || !matches!(chars[i], '[' | '(' | '{' | '>')
            {
                continue;
            }
            // Opening shape characters, then the label up to its closer.
            let mut j = i;
            while j < chars.len() && matches!(chars[j], '[' | '(' | '{' | '>' | '/' | '\\') {
                j += 1;
            }
            let label: String;
            if j < chars.len() && chars[j] == '"' {
                let lstart = j + 1;
                let mut k = lstart;
                while k < chars.len() && chars[k] != '"' {
                    k += 1;
                }
                label = chars[lstart..k.min(chars.len())].iter().collect();
                j = k + 1;
            } else {
                let lstart = j;
                let mut k = lstart;
                while k < chars.len() && !matches!(chars[k], ']' | ')' | '}') {
                    k += 1;
                }
                label = chars[lstart..k]
                    .iter()
                    .collect::<String>()
                    .trim_end_matches(['/', '\\'])
                    .to_string();
                j = k;
            }
            while j < chars.len() && matches!(chars[j], ']' | ')' | '}' | '/' | '\\') {
                j += 1;
            }
            let label = label.trim().to_string();
            if !label.is_empty() && !out.iter().any(|(nid, _)| *nid == id) {
                out.push((id, label));
            }
            i = j;
        }
    }
    out
}

/// Aliases surface in Obsidian's link suggestions; two notes sharing one makes
/// the suggestion list ambiguous. Doctrack does not resolve `[[Alias]]` itself,
/// matching Obsidian, so this only warns.
fn check_aliases(
    index: &Index,
    note_path: &Path,
    aliases: &[String],
    issues: &mut Vec<ValidationIssue>,
) {
    for alias in aliases {
        let wanted = alias.trim().to_lowercase();
        if wanted.is_empty() {
            continue;
        }
        let mut clashes: Vec<String> = index
            .vault_notes
            .iter()
            .filter(|e| e.key().as_path() != note_path)
            .filter(|e| {
                let other = e.value();
                let stem = other
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                stem == wanted
                    || other.title.to_lowercase() == wanted
                    || other
                        .frontmatter
                        .aliases
                        .iter()
                        .any(|a| a.trim().to_lowercase() == wanted)
            })
            .map(|e| {
                e.key()
                    .strip_prefix(&index.vault_root)
                    .unwrap_or(e.key())
                    .display()
                    .to_string()
            })
            .collect();
        clashes.sort();
        if !clashes.is_empty() {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Warning,
                kind: IssueKind::AliasCollision,
                message: format!(
                    "ALIAS COLLISION: alias `{alias}` also names {}",
                    clashes.join(", ")
                ),
                range: None,
            });
        }
    }
}

#[cfg(test)]
mod mermaid_tests {
    use super::*;

    #[test]
    fn unescaped_table_links_warn() {
        let mut issues = Vec::new();
        check_table_links("| [[a\\|A]] | ok |\n", &mut issues);
        assert!(issues.is_empty());
        check_table_links("\n| [[a|A]] | broken |\n", &mut issues);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, IssueKind::TableLinkPipe);
        assert!(issues[0].message.contains("line 2 `[[a|A]]`"));
        assert!(issues[0].message.contains("`[[a\\|A]]`"));
    }

    #[test]
    fn generated_notes_warn_on_hand_edits() {
        let body = "\n# Inventory\n\n| a | b |\n";
        let fm = |hash: Option<String>| crate::vault::Frontmatter {
            generated: true,
            generated_hash: hash,
            ..Default::default()
        };
        let mut issues = Vec::new();
        check_generated(
            &fm(Some(crate::vault::generated_body_hash(body))),
            body,
            &mut issues,
        );
        assert!(issues.is_empty());
        check_generated(
            &fm(Some(crate::vault::generated_body_hash("other"))),
            body,
            &mut issues,
        );
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.starts_with("HAND-EDITED GENERATED NOTE"));
        check_generated(&fm(None), body, &mut issues);
        assert!(issues[1].message.starts_with("GENERATED NOTE WITHOUT HASH"));
        assert!(issues.iter().all(|i| i.kind == IssueKind::GeneratedEdited));
    }

    #[test]
    fn machine_audience_is_a_stray_tag() {
        let mut issues = Vec::new();
        let tags = [
            "doctrack/type/spec",
            "doctrack/status/active",
            "doctrack/audience/machine",
        ]
        .map(String::from);
        check_tags(&tags, &mut issues);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, IssueKind::StrayTag);
        assert!(issues[0].message.contains("generated: true"));
    }

    #[test]
    fn summaries_over_40_words_warn() {
        let mut issues = Vec::new();
        check_summary(Some(&"word ".repeat(40)), &mut issues);
        check_summary(None, &mut issues);
        assert!(issues.is_empty());
        check_summary(Some(&"word ".repeat(41)), &mut issues);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, IssueKind::LongSummary);
        assert_eq!(issues[0].severity, IssueSeverity::Warning);
        assert!(issues[0].message.starts_with("LONG SUMMARY: 41 words"));
    }

    #[test]
    fn targets_use_labels_or_ids() {
        let block = "flowchart LR\n  A[features/auth|Auth] --> B(\"Token Store\")\n  C{{Decide}}\n  plain\n  A-->D([Session])\n  class A,B,plain,D internal-link;\n";
        let t = mermaid_link_targets(block);
        assert_eq!(
            t,
            vec!["features/auth|Auth", "Token Store", "plain", "Session"]
        );
    }

    #[test]
    fn no_internal_link_class_means_no_targets() {
        assert!(mermaid_link_targets("graph TD\n A[x] --> B[y]\n").is_empty());
    }
}
