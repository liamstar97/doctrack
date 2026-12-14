//! Code references in a note, with the place each one sits.
//!
//! [`scan`] reads a note's whole text, frontmatter included, and returns every
//! reference to code it holds: `files:` entries, File Registry rows, and
//! inline backtick spans that name a path or a symbol. Each carries the line
//! and columns of its text, so diagnostics, document links, definition from a
//! note and the navigation cache can point at the exact span.
//!
//! A symbol span followed straight away by a path span on the same list item
//! or table row is one reference to that symbol in that file (the pair form
//! the Key Symbols section uses): `` `handle_hover` `crates/dt-lsp/src/hover.rs` ``.

use serde::{Deserialize, Serialize};

/// Where a reference sits in a note: a 0-based line of the note file and a
/// half-open range of columns in UTF-16 code units, the unit LSP uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub line: u32,
    pub start: u32,
    pub end: u32,
}

impl Span {
    /// True when the 0-based `line` and UTF-16 `col` fall inside the span.
    pub fn contains(&self, line: u32, col: u32) -> bool {
        self.line == line && col >= self.start && col <= self.end
    }
}

/// Which part of the note a reference came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefSource {
    /// A `files:` or `file-registry:` frontmatter entry.
    Frontmatter,
    /// The first cell of a Markdown table row.
    RegistryTable,
    /// An inline backtick span in the body.
    Inline,
}

/// What a reference points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RefTarget {
    /// A file, with an optional 1-based line.
    File {
        path: String,
        line: Option<u32>,
        /// True when this path is the second half of a pair.
        paired: bool,
    },
    /// A symbol by name, optionally with its type and, in the pair form, the
    /// file that defines it.
    Symbol {
        name: String,
        parent: Option<String>,
        file: Option<String>,
        file_span: Option<Span>,
    },
}

/// One code reference in a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteRef {
    pub span: Span,
    /// The span's text as written, without backticks or quotes.
    pub text: String,
    pub source: RefSource,
    pub target: RefTarget,
    /// True for a reference under a "Key symbols" heading.
    pub key_symbols: bool,
}

impl NoteRef {
    /// The symbol name and type of a symbol reference.
    pub fn symbol(&self) -> Option<(&str, Option<&str>)> {
        match &self.target {
            RefTarget::Symbol { name, parent, .. } => Some((name, parent.as_deref())),
            RefTarget::File { .. } => None,
        }
    }

    /// The paired file of a symbol reference.
    pub fn paired_file(&self) -> Option<&str> {
        match &self.target {
            RefTarget::Symbol { file, .. } => file.as_deref(),
            RefTarget::File { .. } => None,
        }
    }
}

/// Frontmatter keys whose list items are file paths.
const FILE_KEYS: &[&str] = &["files", "file-registry", "file_registry"];

/// Every code reference in a note's text, in document order.
pub fn scan(content: &str) -> Vec<NoteRef> {
    let lines: Vec<&str> = content.lines().collect();
    let mut refs = Vec::new();
    let body_start = scan_frontmatter(&lines, &mut refs);

    let mut in_fence = false;
    let mut key_symbols = false;
    for (i, line) in lines.iter().enumerate().skip(body_start) {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim().to_ascii_lowercase();
            key_symbols = heading.starts_with("key symbols");
            continue;
        }
        scan_body_line(i as u32, line, key_symbols, &mut refs);
    }
    refs
}

/// Read file entries from the frontmatter and return the first body line.
fn scan_frontmatter(lines: &[&str], refs: &mut Vec<NoteRef>) -> usize {
    if lines.first().map(|l| l.trim_end()) != Some("---") {
        return 0;
    }
    let mut key: Option<String> = None;
    for (i, line) in lines.iter().enumerate().skip(1) {
        if line.trim_end() == "---" {
            return i + 1;
        }
        let in_file_key = key.as_deref().is_some_and(|k| FILE_KEYS.contains(&k));
        if !line.starts_with([' ', '\t', '-']) {
            let Some((k, rest)) = line.split_once(':') else {
                key = None;
                continue;
            };
            key = Some(k.trim().to_string());
            let value = rest.trim();
            if FILE_KEYS.contains(&k.trim()) && !value.is_empty() && !value.starts_with('[') {
                let offset = line.len() - rest.trim_start().len();
                push_frontmatter(i, line, offset, rest.trim_start(), refs);
            }
            continue;
        }
        if in_file_key {
            let stripped = line.trim_start();
            if let Some(item) = stripped.strip_prefix("- ") {
                let offset = line.len() - item.len();
                push_frontmatter(i, line, offset, item, refs);
            }
        }
    }
    // No closing `---`: the whole file is frontmatter that doesn't parse.
    lines.len()
}

fn push_frontmatter(i: usize, line: &str, offset: usize, raw: &str, refs: &mut Vec<NoteRef>) {
    let raw = raw.trim_end();
    let (text, lead) = strip_quotes(raw);
    if text.is_empty() {
        return;
    }
    let start = offset + lead;
    let (path, file_line) = split_line_suffix(text);
    refs.push(NoteRef {
        span: span_of(i as u32, line, start, start + text.len()),
        text: text.to_string(),
        source: RefSource::Frontmatter,
        target: RefTarget::File {
            path: path.to_string(),
            line: file_line,
            paired: false,
        },
        key_symbols: false,
    });
}

fn strip_quotes(raw: &str) -> (&str, usize) {
    for q in ['"', '\''] {
        if let Some(inner) = raw.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return (inner, 1);
        }
    }
    (raw, 0)
}

/// A backtick span on one line: byte range of its content.
struct RawSpan<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

fn backtick_spans(line: &str) -> Vec<RawSpan<'_>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(open) = line[pos..].find('`') {
        let start = pos + open + 1;
        let Some(close) = line[start..].find('`') else {
            break;
        };
        let end = start + close;
        let raw = &line[start..end];
        let lead = raw.len() - raw.trim_start().len();
        let text = raw.trim();
        if !text.is_empty() {
            out.push(RawSpan {
                text,
                start: start + lead,
                end: start + lead + text.len(),
            });
        }
        pos = end + 1;
    }
    out
}

fn is_list_item(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// True when `prefix`, the text before a span's opening backtick, holds only a
/// list marker or the start of a table cell, give or take bold or italic marks.
fn opens_item(prefix: &str) -> bool {
    let strip = |t: &str| {
        t.trim_matches(|c: char| c.is_whitespace() || c == '*' || c == '_')
            .is_empty()
    };
    if let Some(cell) = prefix.rsplit_once('|') {
        return strip(cell.1);
    }
    let t = prefix.trim_start();
    let rest = ["- ", "* ", "+ "]
        .iter()
        .find_map(|m| t.strip_prefix(m))
        .or_else(|| {
            let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
            (digits > 0)
                .then(|| {
                    t[digits..]
                        .strip_prefix(". ")
                        .or_else(|| t[digits..].strip_prefix(") "))
                })
                .flatten()
        });
    rest.is_some_and(strip)
}

fn is_table_row(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && !t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn scan_body_line(i: u32, line: &str, key_symbols: bool, refs: &mut Vec<NoteRef>) {
    let row = is_table_row(line);
    let pairable = row || is_list_item(line);

    // The first cell of a table row is a File Registry entry when it names a
    // path, with or without backticks.
    let mut first_cell_span: Option<(usize, usize)> = None;
    if row {
        let lead = line.find('|').unwrap_or(0) + 1;
        let cell_end = line[lead..]
            .find('|')
            .map(|e| lead + e)
            .unwrap_or(line.len());
        let cell = &line[lead..cell_end];
        let inner_start = lead + (cell.len() - cell.trim_start().len());
        let trimmed = cell.trim();
        let (text, offset) = match trimmed.strip_prefix('`').and_then(|t| t.strip_suffix('`')) {
            Some(t) => (t.trim(), 1 + (t.len() - t.trim_start().len())),
            None => (trimmed, 0),
        };
        if crate::vault::looks_like_path(split_line_suffix(text).0) {
            let start = inner_start + offset;
            let (path, file_line) = split_line_suffix(text);
            refs.push(NoteRef {
                span: span_of(i, line, start, start + text.len()),
                text: text.to_string(),
                source: RefSource::RegistryTable,
                target: RefTarget::File {
                    path: path.to_string(),
                    line: file_line,
                    paired: false,
                },
                key_symbols,
            });
            first_cell_span = Some((start, start + text.len()));
        }
    }

    let spans = backtick_spans(line);
    let mut line_refs: Vec<NoteRef> = Vec::new();
    for s in &spans {
        if first_cell_span == Some((s.start, s.end)) {
            // Already recorded as the registry entry. Keep a placeholder so
            // the pair rule still sees what follows it.
            line_refs.push(NoteRef {
                span: span_of(i, line, s.start, s.end),
                text: s.text.to_string(),
                source: RefSource::RegistryTable,
                target: RefTarget::File {
                    path: String::new(),
                    line: None,
                    paired: false,
                },
                key_symbols,
            });
            continue;
        }
        let span = span_of(i, line, s.start, s.end);
        let target = if crate::vault::looks_like_path(split_line_suffix(s.text).0) {
            let (path, file_line) = split_line_suffix(s.text);
            RefTarget::File {
                path: path.to_string(),
                line: file_line,
                paired: false,
            }
        } else if let Some((parent, name)) = symbol_text(s.text) {
            RefTarget::Symbol {
                name: name.to_string(),
                parent: parent.map(str::to_string),
                file: None,
                file_span: None,
            }
        } else {
            continue;
        };
        line_refs.push(NoteRef {
            span,
            text: s.text.to_string(),
            source: RefSource::Inline,
            target,
            key_symbols,
        });
    }

    if pairable {
        // Two spans pair only when nothing but a joining word or mark sits
        // between them, so `a` calls `b` in `src/x.rs` pairs `b` alone.
        let joined = |a: &NoteRef, b: &NoteRef| {
            let between = utf16_slice(line, a.span.end + 1, b.span.start.saturating_sub(1));
            matches!(
                between.trim_matches(|c: char| c.is_whitespace() || c == '*' || c == '_'),
                "" | "|" | "in" | "from" | "-" | "\u{2014}" | "\u{2013}" | ":" | "("
            )
        };
        // Outside a Key Symbols section, `x` in `path` is often a use, not a
        // definition ("calls `render` in `tests/ui.ts`"), so a pair there
        // must open its bullet or table cell.
        let heads = |a: &NoteRef| {
            key_symbols || opens_item(&utf16_slice(line, 0, a.span.start.saturating_sub(1)))
        };
        for k in 0..line_refs.len().saturating_sub(1) {
            if !joined(&line_refs[k], &line_refs[k + 1]) || !heads(&line_refs[k]) {
                continue;
            }
            let (head, tail) = line_refs.split_at_mut(k + 1);
            let (sym, next) = (&mut head[k], &mut tail[0]);
            let next_span = next.span;
            let RefTarget::File {
                path,
                line: None,
                paired,
            } = &mut next.target
            else {
                continue;
            };
            if path.is_empty() {
                // The first cell of a row is never the second half of a pair.
                continue;
            }
            if let RefTarget::Symbol {
                file, file_span, ..
            } = &mut sym.target
                && file.is_none()
            {
                *file = Some(path.clone());
                *file_span = Some(next_span);
                *paired = true;
            }
        }
    }

    refs.extend(
        line_refs
            .into_iter()
            .filter(|r| !matches!(&r.target, RefTarget::File { path, .. } if path.is_empty())),
    );
}

/// A span that names a symbol: a bare identifier or a qualified name such as
/// `Index::resolve` or `Session.refresh`.
fn symbol_text(text: &str) -> Option<(Option<&str>, &str)> {
    if text.contains(' ') || text.contains('/') {
        return None;
    }
    crate::symbols::split_qualified(text)
}

/// Split `src/auth.rs:42` into the path and its line.
fn split_line_suffix(text: &str) -> (&str, Option<u32>) {
    if let Some((path, line)) = text.rsplit_once(':')
        && let Ok(n) = line.parse::<u32>()
    {
        return (path, Some(n));
    }
    (text, None)
}

/// The text of `line` between two UTF-16 columns.
fn utf16_slice(line: &str, start: u32, end: u32) -> String {
    if end <= start {
        return String::new();
    }
    let units: Vec<u16> = line.encode_utf16().collect();
    let end = (end as usize).min(units.len());
    let start = (start as usize).min(end);
    String::from_utf16_lossy(&units[start..end])
}

/// A span from byte offsets on `line`, in UTF-16 columns.
fn span_of(i: u32, line: &str, start: usize, end: usize) -> Span {
    let col = |b: usize| line.get(..b).map(|s| s.encode_utf16().count()).unwrap_or(b) as u32;
    Span {
        line: i,
        start: col(start),
        end: col(end),
    }
}

/// The 0-based line where the body starts, after the frontmatter.
pub fn body_line_offset(content: &str) -> u32 {
    let lines: Vec<&str> = content.lines().collect();
    let mut sink = Vec::new();
    scan_frontmatter(&lines, &mut sink) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\nfiles:\n  - crates/dt-lsp/src/hover.rs\n  - \"src/b.rs\"\nsummary: x\n---\n# Hover\n\nSee `src/c.rs:12` and `helper`.\n\n```rust\nfn `ignored`\n```\n\n## Key symbols\n\n- `handle_hover` `crates/dt-lsp/src/hover.rs` builds the reply\n- `Index::resolve` in `crates/dt-index/src/index.rs`\n\n| Symbol | File |\n|---|---|\n| `Session.refresh` | `src/session.ts` |\n";

    fn find<'a>(refs: &'a [NoteRef], text: &str) -> &'a NoteRef {
        refs.iter()
            .find(|r| r.text == text)
            .unwrap_or_else(|| panic!("no ref {text} in {refs:#?}"))
    }

    #[test]
    fn frontmatter_entries_have_positions() {
        let refs = scan(NOTE);
        let a = find(&refs, "crates/dt-lsp/src/hover.rs");
        assert_eq!(a.source, RefSource::Frontmatter);
        assert_eq!(
            a.span,
            Span {
                line: 2,
                start: 4,
                end: 30
            }
        );
        let b = find(&refs, "src/b.rs");
        assert_eq!(
            b.span,
            Span {
                line: 3,
                start: 5,
                end: 13
            }
        );
    }

    #[test]
    fn inline_paths_and_symbols_have_positions() {
        let refs = scan(NOTE);
        let c = find(&refs, "src/c.rs:12");
        assert_eq!(
            c.span,
            Span {
                line: 8,
                start: 5,
                end: 16
            }
        );
        assert!(
            matches!(&c.target, RefTarget::File { path, line: Some(12), .. } if path == "src/c.rs")
        );
        let h = find(&refs, "helper");
        assert_eq!(h.symbol(), Some(("helper", None)));
        assert!(!h.key_symbols);
        assert!(
            refs.iter().all(|r| r.text != "ignored"),
            "fenced code is skipped"
        );
    }

    #[test]
    fn outside_key_symbols_a_pair_must_open_its_item() {
        let note = "# T\n\n- `draw` in `src/a.rs` paints\n- **`load`** from `src/b.rs`\n- tests call `render` in `tests/ui.ts`\n| `Cell` | `src/c.rs` |\n";
        let refs = scan(note);
        assert_eq!(find(&refs, "draw").paired_file(), Some("src/a.rs"));
        assert_eq!(find(&refs, "load").paired_file(), Some("src/b.rs"));
        assert_eq!(find(&refs, "render").paired_file(), None);
        assert_eq!(find(&refs, "Cell").paired_file(), Some("src/c.rs"));
    }

    #[test]
    fn a_name_followed_by_a_path_is_a_pair() {
        let refs = scan(NOTE);
        let h = find(&refs, "handle_hover");
        assert_eq!(h.paired_file(), Some("crates/dt-lsp/src/hover.rs"));
        assert!(h.key_symbols);
        assert_eq!(
            h.span,
            Span {
                line: 16,
                start: 3,
                end: 15
            }
        );
        let path = refs
            .iter()
            .find(|r| r.span.line == 16 && r.symbol().is_none())
            .unwrap();
        assert!(matches!(path.target, RefTarget::File { paired: true, .. }));

        let resolve = find(&refs, "Index::resolve");
        assert_eq!(resolve.symbol(), Some(("resolve", Some("Index"))));
        assert_eq!(resolve.paired_file(), Some("crates/dt-index/src/index.rs"));

        // Any other word between the name and the path breaks the pair.
        let refs = scan(
            "# T\n\n## Key symbols\n\n- `run` calls `step` in `src/a.rs`\n- `go` writes `src/b.rs`\n",
        );
        assert_eq!(find(&refs, "run").paired_file(), None);
        assert_eq!(find(&refs, "step").paired_file(), Some("src/a.rs"));
        assert_eq!(find(&refs, "go").paired_file(), None);
    }

    #[test]
    fn a_registry_row_pairs_the_name_in_a_later_cell() {
        let refs = scan(NOTE);
        let r = find(&refs, "Session.refresh");
        assert_eq!(r.symbol(), Some(("refresh", Some("Session"))));
        assert_eq!(r.paired_file(), Some("src/session.ts"));
    }

    #[test]
    fn a_registry_first_cell_is_never_the_second_half_of_a_pair() {
        let refs = scan("# T\n\n| `src/a.rs` | `src/b.rs` |\n|---|---|\n| `src/c.rs` | x |\n");
        let a = find(&refs, "src/a.rs");
        assert_eq!(a.source, RefSource::RegistryTable);
        assert!(refs.iter().all(|r| r.paired_file().is_none()));
        assert_eq!(refs.iter().filter(|r| r.text == "src/a.rs").count(), 1);
    }

    #[test]
    fn prose_lines_never_pair() {
        let refs = scan("# T\n\nCall `run` `src/a.rs` here.\n");
        assert_eq!(find(&refs, "run").paired_file(), None);
    }

    #[test]
    fn columns_count_utf16_units() {
        let refs = scan("# T\n\n- é `run` `src/a.rs`\n");
        assert_eq!(
            find(&refs, "run").span,
            Span {
                line: 2,
                start: 5,
                end: 8
            }
        );
    }

    #[test]
    fn body_offset_skips_frontmatter() {
        assert_eq!(body_line_offset(NOTE), 6);
        assert_eq!(body_line_offset("# T\n"), 0);
    }
}
