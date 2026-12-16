//! Shared lookups for the request handlers: the symbol under the cursor, the
//! note lines that mention a symbol, the reference under the cursor in a note,
//! and the links a hover or a document link points at.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tower_lsp::lsp_types::*;

use dt_index::Index;
use dt_index::index::{DocLink, MatchConfidence, SymbolId};
use dt_index::nav::{NavRef, NavTarget, RefStatus};
use dt_index::refs::Span;
use dt_index::symbols::CodeSymbol;
use dt_index::vault::VaultNote;

/// The command a code lens runs. Arguments: a list of [`NoteTarget`].
pub const OPEN_NOTES: &str = "doctrack.openNotes";
/// Opens the notes for a file in Obsidian. Argument: the file's URI.
pub const OPEN_IN_OBSIDIAN: &str = "doctrack.openInObsidian";
/// Lists the notes for a file without opening anything, so an editor
/// extension can show a count. Argument: the file's URI. Returns a list of
/// [`NoteTarget`].
pub const NOTES_FOR_FILE: &str = "doctrack.notesForFile";

/// A note line to open, as a code lens or command argument carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteTarget {
    pub uri: Url,
    pub line: u32,
    pub title: String,
}

/// A note that documents a symbol, and where in the note it does.
#[derive(Debug, Clone)]
pub struct Mention {
    pub doc: DocLink,
    pub range: Range,
    /// True when the note names the symbol itself, not only its file.
    pub named: bool,
}

impl Mention {
    pub fn location(&self) -> Option<Location> {
        Some(Location {
            uri: Url::from_file_path(&self.doc.note_path).ok()?,
            range: self.range,
        })
    }

    pub fn target(&self) -> Option<NoteTarget> {
        Some(NoteTarget {
            uri: Url::from_file_path(&self.doc.note_path).ok()?,
            line: self.range.start.line,
            title: self.doc.note_title.clone(),
        })
    }
}

pub fn span_range(span: &Span) -> Range {
    Range {
        start: Position::new(span.line, span.start),
        end: Position::new(span.line, span.end),
    }
}

/// The range of a symbol's name.
pub fn name_range(sym: &CodeSymbol) -> Range {
    let len = sym.name.encode_utf16().count() as u32;
    Range {
        start: Position::new(sym.start_line, sym.col),
        end: Position::new(sym.start_line, sym.col + len),
    }
}

/// True when `pos` falls on `sym`'s declaration name.
/// With `inclusive_end`, a cursor sitting directly after the last character
/// of the name (e.g. `foo|()`) still counts.
pub fn name_contains(sym: &CodeSymbol, pos: Position, inclusive_end: bool) -> bool {
    if sym.name.is_empty() || pos.line != sym.start_line {
        return false;
    }
    let r = name_range(sym);
    pos.character >= r.start.character
        && if inclusive_end {
            pos.character <= r.end.character
        } else {
            pos.character < r.end.character
        }
}

/// The symbol whose declaration name covers `pos`, if any.
pub fn symbol_at(
    index: &Index,
    path: &Path,
    pos: Position,
    inclusive_end: bool,
) -> Option<CodeSymbol> {
    let symbols = index.code_symbols.get(path)?;
    symbols
        .value()
        .iter()
        .find(|s| name_contains(s, pos, inclusive_end))
        .cloned()
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every note that documents `sym` in `file`, each at the line that names it.
/// With `verified_only`, title-similarity guesses are left out. Notes that
/// only list the symbol's file come last.
pub fn mentions(index: &Index, file: &Path, sym: &CodeSymbol, verified_only: bool) -> Vec<Mention> {
    let id = SymbolId::of(file, sym);
    let file_rel = rel(&index.root, file);
    let mut out: Vec<Mention> = index
        .docs_for(&id)
        .into_iter()
        .filter(|d| !verified_only || d.confidence.is_verified())
        .map(|doc| {
            let found = index
                .vault_notes
                .get(&doc.note_path)
                .and_then(|note| mention_span(index, &note, &file_rel, sym));
            Mention {
                doc,
                range: found.map(|(s, _)| span_range(&s)).unwrap_or_default(),
                named: found.is_some_and(|(_, named)| named),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.named
            .cmp(&a.named)
            .then_with(|| rank(a.doc.confidence).cmp(&rank(b.doc.confidence)))
            .then_with(|| a.doc.note_path.cmp(&b.doc.note_path))
    });
    out
}

/// The notes that name `sym` itself. A note that only lists the file
/// documents every symbol in it, so it gets no lens or reference.
pub fn naming(index: &Index, file: &Path, sym: &CodeSymbol, verified_only: bool) -> Vec<Mention> {
    mentions(index, file, sym, verified_only)
        .into_iter()
        .filter(|m| m.named)
        .collect()
}

fn rank(c: MatchConfidence) -> u8 {
    match c {
        MatchConfidence::Exact => 0,
        MatchConfidence::Strong => 1,
        MatchConfidence::Fuzzy => 2,
    }
}

/// The span in `note` that names `sym`: a reference that resolves to it,
/// else any reference with its name, else a reference to its file. The flag
/// is false for the last case.
fn mention_span(
    index: &Index,
    note: &VaultNote,
    file_rel: &str,
    sym: &CodeSymbol,
) -> Option<(Span, bool)> {
    let named: Vec<_> = note
        .refs
        .iter()
        .filter(|r| {
            r.symbol().is_some_and(|(name, parent)| {
                name == sym.name && (parent.is_none() || parent == sym.parent.as_deref())
            })
        })
        .collect();
    let resolves_here = |r: &&&dt_index::refs::NoteRef| {
        dt_index::nav::resolve_ref(index, note, r).is_some_and(|n| {
            n.all_targets()
                .iter()
                .any(|t| t.file == file_rel && t.line == sym.start_line)
        })
    };
    named
        .iter()
        .find(resolves_here)
        .or_else(|| named.first())
        .map(|r| (r.span, true))
        .or_else(|| {
            note.refs
                .iter()
                .find(|r| {
                    r.symbol().is_none()
                        && dt_index::nav::resolve_ref(index, note, r)
                            .is_some_and(|n| n.all_targets().iter().any(|t| t.file == file_rel))
                })
                .map(|r| (r.span, false))
        })
}

/// Notes about a whole file: notes that name it by path first, then notes
/// that document one of its symbols. One entry per note. Index notes (such as
/// `_project.md`) are skipped so they do not appear on every file in the repo.
pub fn notes_for_file(index: &Index, file: &Path) -> Vec<DocLink> {
    let mut out: Vec<DocLink> = Vec::new();
    let mut paths: Vec<PathBuf> = index.vault_notes.iter().map(|e| e.key().clone()).collect();
    paths.sort();
    for path in paths {
        let Some(note) = index.vault_notes.get(&path) else {
            continue;
        };
        if note.note_type == "index" {
            continue;
        }
        if note
            .file_refs
            .iter()
            .any(|r| index.resolve_file_ref(r).iter().any(|p| p == file))
        {
            out.push(DocLink {
                note_path: path.clone(),
                note_title: note.title.clone(),
                note_type: note.note_type.clone(),
                context: note.summary.clone(),
                confidence: MatchConfidence::Exact,
            });
        }
    }
    if let Some(symbols) = index.code_symbols.get(file) {
        for sym in symbols.value() {
            for doc in index.docs_for(&SymbolId::of(file, sym)) {
                if doc.note_type != "index"
                    && doc.confidence.is_verified()
                    && !out.iter().any(|d| d.note_path == doc.note_path)
                {
                    out.push(doc);
                }
            }
        }
    }
    out
}

/// Notes for `file` as [`NoteTarget`] entries pointing at line 0 of each note.
pub fn file_note_targets(index: &Index, file: &Path) -> Vec<NoteTarget> {
    notes_for_file(index, file)
        .into_iter()
        .filter_map(|d| {
            Some(NoteTarget {
                uri: Url::from_file_path(&d.note_path).ok()?,
                line: 0,
                title: d.note_title,
            })
        })
        .collect()
}

/// The note at `path`, cloned out of the index.
pub fn note(index: &Index, path: &Path) -> Option<VaultNote> {
    if !path.starts_with(&index.vault_root) {
        return None;
    }
    index.vault_notes.get(path).map(|n| n.value().clone())
}

/// The reference under the cursor, resolved. The backticks count as part of
/// the reference, so a click on either one finds it.
pub fn ref_at(index: &Index, note: &VaultNote, pos: Position) -> Option<NavRef> {
    let r = note.refs.iter().find(|r| {
        r.span.line == pos.line
            && pos.character + 1 >= r.span.start
            && pos.character <= r.span.end + 1
    })?;
    dt_index::nav::resolve_ref(index, note, r)
}

/// Absolute path of a target.
pub fn target_path(index: &Index, t: &NavTarget) -> PathBuf {
    index.root.join(&t.file)
}

/// Where a target points, as an editor location.
pub fn target_location(index: &Index, t: &NavTarget) -> Option<Location> {
    let uri = Url::from_file_path(target_path(index, t)).ok()?;
    let len = t
        .name
        .as_deref()
        .map(|n| n.encode_utf16().count() as u32)
        .unwrap_or(0);
    Some(Location {
        uri,
        range: Range {
            start: Position::new(t.line, t.col),
            end: Position::new(t.line, t.col + len),
        },
    })
}

/// Targets a reference can be followed to: its one target, or every
/// candidate when it is ambiguous. Missing and stale references have none.
pub fn followable(r: &NavRef) -> Vec<&NavTarget> {
    match r.status {
        RefStatus::Resolved | RefStatus::Moved | RefStatus::Ambiguous => r.all_targets(),
        RefStatus::Missing | RefStatus::Stale => Vec::new(),
    }
}

/// The code symbol a target names, when it names one.
pub fn target_symbol(index: &Index, t: &NavTarget) -> Option<(PathBuf, CodeSymbol)> {
    let name = t.name.as_deref()?;
    let path = target_path(index, t);
    let sym = index
        .code_symbols
        .get(&path)?
        .value()
        .iter()
        .find(|s| s.name == name && s.start_line == t.line && s.parent == t.parent)
        .cloned()?;
    Some((path, sym))
}

/// A file URI that opens at a 1-based line in VS Code and Zed, as
/// `file:///path#L12`.
pub fn file_link(path: &Path, line0: u32) -> Option<Url> {
    let mut url = Url::from_file_path(path).ok()?;
    url.set_fragment(Some(&format!("L{}", line0 + 1)));
    Some(url)
}

/// An `obsidian://open?path=` link. The path form is used, not `vault=`,
/// because every doctrack vault folder is named `.doctrack` and a
/// name-based link would open the wrong project.
pub fn obsidian_link(path: &Path) -> Option<Url> {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut encoded = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    Url::parse(&format!("obsidian://open?path={encoded}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn links_encode_the_path_and_a_one_based_line() {
        let p = Path::new("/home/me/My Project/.doctrack/a b.md");
        assert_eq!(
            file_link(p, 11).unwrap().as_str(),
            "file:///home/me/My%20Project/.doctrack/a%20b.md#L12"
        );
        assert_eq!(
            obsidian_link(p).unwrap().as_str(),
            "obsidian://open?path=/home/me/My%20Project/.doctrack/a%20b.md"
        );
    }

    #[test]
    fn symbol_at_matches_only_the_declaration_name() {
        let fx = Fixture::new("nav-symbol-at");
        let lib = fx.abs("src/lib.rs");
        // `pub fn new() -> Self {` is on line 2; `new` is cols 7..10.
        assert_eq!(
            symbol_at(&fx.index, &lib, Position::new(2, 7), false)
                .unwrap()
                .name,
            "new"
        );
        assert_eq!(
            symbol_at(&fx.index, &lib, Position::new(2, 9), false)
                .unwrap()
                .name,
            "new"
        );
        assert!(symbol_at(&fx.index, &lib, Position::new(2, 10), false).is_none());
        assert_eq!(
            symbol_at(&fx.index, &lib, Position::new(2, 10), true)
                .unwrap()
                .name,
            "new"
        );
        // Keyword before name, whitespace, and body line do not match.
        assert!(symbol_at(&fx.index, &lib, Position::new(2, 0), true).is_none());
        assert!(symbol_at(&fx.index, &lib, Position::new(2, 6), true).is_none());
        assert!(symbol_at(&fx.index, &lib, Position::new(3, 1), true).is_none());
    }

    #[test]
    fn notes_for_file_skips_index_notes() {
        let fx = Fixture::new("nav-skip-index");
        std::fs::write(
            fx.abs(".doctrack/_project.md"),
            "---\nproject: test\ntype: index\nfiles:\n  - src/lib.rs\n---\n# Test\n",
        )
        .unwrap();
        let index = Index::new(fx.root.clone(), fx.root.join(".doctrack"));
        index.build().unwrap();
        let titles: Vec<String> = notes_for_file(&index, &fx.abs("src/lib.rs"))
            .into_iter()
            .map(|d| d.note_title)
            .collect();
        assert!(!titles.contains(&"Test".to_string()), "{titles:?}");
        assert!(titles.contains(&"Store".to_string()), "{titles:?}");
        assert!(titles.contains(&"Other".to_string()), "{titles:?}");
    }
}
