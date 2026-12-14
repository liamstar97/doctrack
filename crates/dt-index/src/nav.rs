//! Navigation data: what each code reference in the vault resolves to.
//!
//! [`resolve_ref`] turns one [`NoteRef`] into its targets. [`NavCache`] holds
//! the result for the whole vault and is written to
//! `.doctrack/.cache/nav-v1.json` after each full index build, so tools that
//! can't link Rust (an Obsidian plugin, editor extensions, scripts) can read
//! it. The language server keeps the same data in memory.
//!
//! Lines and columns are 0-based, and columns count UTF-16 code units, as in
//! LSP. Add 1 to a line for an editor link.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::index::{Index, SymbolId};
use crate::refs::{NoteRef, RefTarget, Span};
use crate::symbols::CodeSymbol;
use crate::vault::{FileRef, FileRefSource, VaultNote};

/// The navigation cache format version, part of the file name.
pub const NAV_VERSION: u32 = 1;
const NAV_FILE: &str = "nav-v1.json";

/// Past this many definitions a bare name names nothing in particular.
pub const MAX_CANDIDATES: usize = 8;

/// What a reference resolved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefStatus {
    /// One target.
    Resolved,
    /// Several targets, all listed.
    Ambiguous,
    /// A paired name not defined in its file, and not in exactly one other.
    Missing,
    /// A paired name not in its file but defined in exactly one other file.
    Moved,
    /// A path that names no file.
    Stale,
}

/// One place a reference points at, in project-relative terms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavTarget {
    pub file: String,
    pub line: u32,
    pub col: u32,
    /// The symbol name, or `None` for a reference to a whole file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

/// One reference in a note and what it resolved to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavRef {
    pub span: Span,
    pub text: String,
    /// The single target, set when `status` is `resolved` or `moved`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<NavTarget>,
    /// Every candidate when `status` is `ambiguous`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<NavTarget>,
    /// `exact` for frontmatter, registry rows, paths, pairs and a name
    /// defined once in the note's own files; `strong` for a bare name
    /// matched by its definitions alone.
    pub confidence: String,
    pub status: RefStatus,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub key_symbols: bool,
}

impl NavRef {
    /// Every target, single or ambiguous.
    pub fn all_targets(&self) -> Vec<&NavTarget> {
        self.target.iter().chain(self.targets.iter()).collect()
    }
}

/// A note that mentions a symbol, and the line it does it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteMention {
    pub path: String,
    pub line: u32,
}

/// A symbol and the notes that point at it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSymbol {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub line: u32,
    pub notes: Vec<NoteMention>,
}

/// The whole navigation cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavCache {
    pub version: u32,
    pub root: String,
    /// Vault-relative note path to its references.
    pub notes: BTreeMap<String, Vec<NavRef>>,
    /// Project-relative code file to the symbols notes point at.
    pub files: BTreeMap<String, Vec<FileSymbol>>,
}

/// Path of the navigation cache in a vault.
pub fn nav_path(vault_root: &Path) -> PathBuf {
    crate::cache::cache_dir(vault_root).join(NAV_FILE)
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn symbol_target(index: &Index, file: &Path, sym: &CodeSymbol) -> NavTarget {
    NavTarget {
        file: rel(&index.root, file),
        line: sym.start_line,
        col: sym.col,
        name: Some(sym.name.clone()),
        parent: sym.parent.clone(),
        kind: Some(sym.kind.to_string()),
        lang: crate::symbols::language_name(file).map(str::to_string),
    }
}

fn file_target(index: &Index, file: &Path, line: Option<u32>) -> NavTarget {
    NavTarget {
        file: rel(&index.root, file),
        line: line.map(|l| l.saturating_sub(1)).unwrap_or(0),
        col: 0,
        name: None,
        parent: None,
        kind: None,
        lang: crate::symbols::language_name(file).map(str::to_string),
    }
}

/// The symbols called `name` (with type `parent`, when given) in `file`.
pub fn symbols_named(
    index: &Index,
    file: &Path,
    name: &str,
    parent: Option<&str>,
) -> Vec<CodeSymbol> {
    index
        .code_symbols
        .get(file)
        .map(|syms| {
            syms.value()
                .iter()
                .filter(|s| s.name == name && parent.is_none_or(|p| s.parent.as_deref() == Some(p)))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Every definition of `name`, narrowed to `parent` when given, in a stable
/// order.
pub fn definitions(index: &Index, name: &str, parent: Option<&str>) -> Vec<SymbolId> {
    let mut ids = index.definitions_of(name);
    if let Some(p) = parent {
        ids.retain(|id| id.parent.as_deref() == Some(p));
    }
    ids.sort_by(|a, b| (&a.file, &a.parent).cmp(&(&b.file, &b.parent)));
    ids.dedup();
    ids
}

fn first_symbol(index: &Index, id: &SymbolId) -> Option<CodeSymbol> {
    symbols_named(index, &id.file, &id.name, id.parent.as_deref())
        .into_iter()
        .next()
}

fn inline_ref(path: &str, line: Option<u32>) -> FileRef {
    FileRef {
        path: PathBuf::from(path),
        line,
        source: FileRefSource::InlineCode,
        is_bare_filename: !path.contains('/'),
        paired_only: false,
    }
}

/// Resolve a path written in a note to the project files it can mean.
pub fn resolve_path(index: &Index, path: &str) -> Vec<PathBuf> {
    index.resolve_file_ref(&inline_ref(path, None))
}

/// The files a note lists in its frontmatter, resolved.
pub fn own_files(index: &Index, note: &VaultNote) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = note
        .file_refs
        .iter()
        .filter(|fr| fr.source == FileRefSource::Frontmatter)
        .flat_map(|fr| index.resolve_file_ref(fr))
        .collect();
    files.sort();
    files.dedup();
    files
}

/// What one reference in `note` resolves to, or `None` for a span that
/// names nothing in the project (most prose code spans) or a path that is
/// a pattern, gitignored, or in a historical note.
pub fn resolve_ref(index: &Index, note: &VaultNote, r: &NoteRef) -> Option<NavRef> {
    let base = |status, target, targets, confidence: &str| NavRef {
        span: r.span,
        text: r.text.clone(),
        target,
        targets,
        confidence: confidence.to_string(),
        status,
        key_symbols: r.key_symbols,
    };
    match &r.target {
        RefTarget::File { path, line, .. } => {
            let file_ref = inline_ref(path, *line);
            let paths = index.resolve_file_ref(&file_ref);
            match paths.len() {
                0 if index.unchecked_ref(note, &file_ref).is_some() => None,
                0 => Some(base(RefStatus::Stale, None, vec![], "exact")),
                1 => Some(base(
                    RefStatus::Resolved,
                    Some(file_target(index, &paths[0], *line)),
                    vec![],
                    "exact",
                )),
                _ => Some(base(
                    RefStatus::Ambiguous,
                    None,
                    paths.iter().map(|p| file_target(index, p, *line)).collect(),
                    "exact",
                )),
            }
        }
        RefTarget::Symbol {
            name, parent, file, ..
        } => {
            let parent = parent.as_deref();
            if let Some(path) = file {
                let files = resolve_path(index, path);
                if files.is_empty() {
                    if index.unchecked_ref(note, &inline_ref(path, None)).is_some() {
                        return None;
                    }
                    return Some(base(RefStatus::Stale, None, vec![], "exact"));
                }
                let found: Vec<NavTarget> = files
                    .iter()
                    .flat_map(|f| {
                        symbols_named(index, f, name, parent)
                            .into_iter()
                            .map(|s| symbol_target(index, f, &s))
                            .collect::<Vec<_>>()
                    })
                    .collect();
                return Some(match found.len() {
                    0 => {
                        let elsewhere = definitions(index, name, parent);
                        let distinct: BTreeSet<&PathBuf> =
                            elsewhere.iter().map(|id| &id.file).collect();
                        match (distinct.len(), elsewhere.first()) {
                            (1, Some(id)) => match first_symbol(index, id) {
                                Some(sym) => base(
                                    RefStatus::Moved,
                                    Some(symbol_target(index, &id.file, &sym)),
                                    vec![],
                                    "exact",
                                ),
                                None => base(RefStatus::Missing, None, vec![], "exact"),
                            },
                            _ => base(RefStatus::Missing, None, vec![], "exact"),
                        }
                    }
                    1 => base(
                        RefStatus::Resolved,
                        found.into_iter().next(),
                        vec![],
                        "exact",
                    ),
                    _ => base(RefStatus::Ambiguous, None, found, "exact"),
                });
            }
            if name.chars().count() < 3 {
                return None;
            }
            // A bare name defined once among the note's own files means that
            // one, however many other files define it.
            let own: Vec<NavTarget> = own_files(index, note)
                .iter()
                .flat_map(|f| {
                    symbols_named(index, f, name, parent)
                        .into_iter()
                        .map(|s| symbol_target(index, f, &s))
                        .collect::<Vec<_>>()
                })
                .collect();
            if own.len() == 1 {
                return Some(base(
                    RefStatus::Resolved,
                    own.into_iter().next(),
                    vec![],
                    "exact",
                ));
            }
            let ids = definitions(index, name, parent);
            if ids.len() > MAX_CANDIDATES {
                return None;
            }
            let targets: Vec<NavTarget> = ids
                .iter()
                .filter_map(|id| {
                    first_symbol(index, id).map(|s| symbol_target(index, &id.file, &s))
                })
                .collect();
            match targets.len() {
                0 => None,
                1 => Some(base(
                    RefStatus::Resolved,
                    targets.into_iter().next(),
                    vec![],
                    "strong",
                )),
                _ => Some(base(RefStatus::Ambiguous, None, targets, "strong")),
            }
        }
    }
}

/// Every reference in one note that names something in the project.
pub fn note_refs(index: &Index, note: &VaultNote) -> Vec<NavRef> {
    note.refs
        .iter()
        .filter_map(|r| resolve_ref(index, note, r))
        .collect()
}

/// Counts over the whole vault, for `doctrack nav` and the evaluator.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavSummary {
    pub notes: usize,
    pub refs: usize,
    pub resolved: usize,
    pub ambiguous: usize,
    pub missing: usize,
    pub moved: usize,
    pub stale: usize,
    /// Symbol entries under Key Symbols headings.
    pub key_symbols: usize,
    /// Of those, the ones that resolve to exactly one symbol.
    pub key_symbols_unique: usize,
    pub components: usize,
    /// Component notes with at least one resolved code reference.
    pub components_with_refs: usize,
}

impl NavSummary {
    /// Share of Key Symbols entries that resolve to exactly one symbol, or
    /// `None` when the vault has none.
    pub fn key_symbol_rate(&self) -> Option<f64> {
        (self.key_symbols > 0).then(|| self.key_symbols_unique as f64 / self.key_symbols as f64)
    }

    /// Share of component notes with a resolved code reference.
    pub fn component_ref_rate(&self) -> Option<f64> {
        (self.components > 0).then(|| self.components_with_refs as f64 / self.components as f64)
    }
}

/// Count references across the vault.
pub fn summarize(index: &Index) -> NavSummary {
    let mut sum = NavSummary::default();
    for entry in index.vault_notes.iter() {
        let note = entry.value();
        sum.notes += 1;
        let is_component = note.note_type == "component";
        if is_component {
            sum.components += 1;
        }
        let mut any_resolved = false;
        for r in &note.refs {
            let resolved = resolve_ref(index, note, r);
            if r.key_symbols && r.symbol().is_some() {
                sum.key_symbols += 1;
                if resolved
                    .as_ref()
                    .is_some_and(|n| n.status == RefStatus::Resolved)
                {
                    sum.key_symbols_unique += 1;
                }
            }
            let Some(n) = resolved else { continue };
            sum.refs += 1;
            match n.status {
                RefStatus::Resolved => {
                    sum.resolved += 1;
                    any_resolved = true;
                }
                RefStatus::Ambiguous => sum.ambiguous += 1,
                RefStatus::Missing => sum.missing += 1,
                RefStatus::Moved => sum.moved += 1,
                RefStatus::Stale => sum.stale += 1,
            }
        }
        if is_component && any_resolved {
            sum.components_with_refs += 1;
        }
    }
    sum
}

impl NavCache {
    /// Build the cache from a fully built index.
    pub fn build(index: &Index) -> Self {
        let mut notes = BTreeMap::new();
        let mut files: BTreeMap<String, Vec<FileSymbol>> = BTreeMap::new();
        let mut paths: Vec<PathBuf> = index.vault_notes.iter().map(|e| e.key().clone()).collect();
        paths.sort();
        for path in paths {
            let Some(note) = index.vault_notes.get(&path).map(|n| n.value().clone()) else {
                continue;
            };
            let note_rel = rel(&index.vault_root, &path);
            let refs = note_refs(index, &note);
            for r in &refs {
                if r.status != RefStatus::Resolved {
                    continue;
                }
                let Some(t) = &r.target else { continue };
                let Some(name) = &t.name else { continue };
                let entry = files.entry(t.file.clone()).or_default();
                let mention = NoteMention {
                    path: note_rel.clone(),
                    line: r.span.line,
                };
                match entry
                    .iter_mut()
                    .find(|s| &s.name == name && s.parent == t.parent && s.line == t.line)
                {
                    Some(s) => {
                        if !s.notes.contains(&mention) {
                            s.notes.push(mention);
                        }
                    }
                    None => entry.push(FileSymbol {
                        name: name.clone(),
                        parent: t.parent.clone(),
                        line: t.line,
                        notes: vec![mention],
                    }),
                }
            }
            if !refs.is_empty() {
                notes.insert(note_rel, refs);
            }
        }
        for syms in files.values_mut() {
            syms.sort_by(|a, b| (a.line, &a.name).cmp(&(b.line, &b.name)));
        }
        Self {
            version: NAV_VERSION,
            root: index.root.to_string_lossy().replace('\\', "/"),
            notes,
            files,
        }
    }

    /// Write the cache through a temp file and a rename, so a reader never
    /// sees half a file.
    pub fn save(&self, vault_root: &Path) -> std::io::Result<()> {
        if !vault_root.is_dir() {
            return Ok(());
        }
        let dir = crate::cache::cache_dir(vault_root);
        std::fs::create_dir_all(&dir)?;
        let json = serde_json::to_string(self).map_err(std::io::Error::other)?;
        let tmp = dir.join(format!(
            "{NAV_FILE}.{}.{:?}.tmp",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, dir.join(NAV_FILE)).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Read the cache, or `None` when it is missing, half written, from
    /// another format version, or not valid JSON.
    pub fn load(vault_root: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(nav_path(vault_root)).ok()?;
        match serde_json::from_str::<Self>(&raw) {
            Ok(c) if c.version == NAV_VERSION => Some(c),
            Ok(c) => {
                debug!("ignoring nav cache version {}", c.version);
                None
            }
            Err(e) => {
                debug!("ignoring unreadable nav cache: {e}");
                None
            }
        }
    }
}

/// Build and write the cache, logging rather than failing on an I/O error.
pub fn write(index: &Index) {
    if let Err(e) = NavCache::build(index).save(&index.vault_root) {
        warn!("failed to write the navigation cache: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn project() -> TempDir {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = TempDir(std::env::temp_dir().join(format!(
            "dt-nav-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        )));
        let _ = fs::remove_dir_all(dir.path());
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join(".doctrack/components")).unwrap();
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
        fs::write(
            root.join(".doctrack/components/shape.md"),
            "---\ntitle: Shape\ntype: component\nfiles:\n  - src/shape.rs\n---\n\n# Shape\n\n## Key Symbols\n\n- `area` in `src/shape.rs`\n- `moved_here` in `src/shape.rs`\n- `nowhere` in `src/shape.rs`\n- `draw`\n- `Shape::area`\n- `src/gone.rs`\n",
        )
        .unwrap();
        dir
    }

    fn built(dir: &TempDir) -> Index {
        let index = Index::new(dir.path().to_path_buf(), dir.path().join(".doctrack"));
        index.build().unwrap();
        index
    }

    fn refs_by_text(cache: &NavCache) -> BTreeMap<String, NavRef> {
        cache.notes["components/shape.md"]
            .iter()
            .map(|r| (r.text.clone(), r.clone()))
            .collect()
    }

    #[test]
    fn pairs_names_and_paths_resolve() {
        let dir = project();
        let index = built(&dir);
        let cache = NavCache::build(&index);
        let refs = refs_by_text(&cache);

        let area = refs.values().find(|r| r.text.starts_with("area")).unwrap();
        assert_eq!(area.status, RefStatus::Resolved);
        let t = area.target.as_ref().unwrap();
        assert_eq!(t.file, "src/shape.rs");
        assert_eq!(t.line, 3);
        assert_eq!(t.parent.as_deref(), Some("Shape"));

        let moved = refs
            .values()
            .find(|r| r.text.starts_with("moved_here"))
            .unwrap();
        assert_eq!(moved.status, RefStatus::Moved);
        assert_eq!(moved.target.as_ref().unwrap().file, "src/other.rs");

        let missing = refs
            .values()
            .find(|r| r.text.starts_with("nowhere"))
            .unwrap();
        assert_eq!(missing.status, RefStatus::Missing);

        // Defined in two files, but once in the note's own files.
        let draw = &refs["draw"];
        assert_eq!(draw.status, RefStatus::Resolved);
        assert_eq!(draw.target.as_ref().unwrap().file, "src/shape.rs");

        let qualified = &refs["Shape::area"];
        assert_eq!(qualified.status, RefStatus::Resolved);

        assert_eq!(refs["src/gone.rs"].status, RefStatus::Stale);

        let syms = &cache.files["src/shape.rs"];
        let area_sym = syms.iter().find(|s| s.name == "area").unwrap();
        assert_eq!(area_sym.notes[0].path, "components/shape.md");
    }

    #[test]
    fn build_writes_the_cache_in_one_step() {
        let dir = project();
        let index = built(&dir);
        let path = nav_path(&index.vault_root);
        assert!(path.exists(), "build should write {path:?}");
        let loaded = NavCache::load(&index.vault_root).unwrap();
        assert_eq!(loaded, NavCache::build(&index));
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files left behind: {leftovers:?}"
        );
    }

    #[test]
    fn a_half_written_or_old_cache_is_ignored_and_replaced() {
        let dir = project();
        let vault = dir.path().join(".doctrack");
        fs::create_dir_all(crate::cache::cache_dir(&vault)).unwrap();
        fs::write(nav_path(&vault), "{\"version\":1,\"root\":").unwrap();
        assert!(NavCache::load(&vault).is_none());
        fs::write(
            nav_path(&vault),
            "{\"version\":0,\"root\":\"x\",\"notes\":{},\"files\":{}}",
        )
        .unwrap();
        assert!(NavCache::load(&vault).is_none());
        let index = built(&dir);
        assert_eq!(NavCache::load(&vault).unwrap(), NavCache::build(&index));
    }

    #[test]
    fn the_cache_follows_edits() {
        let dir = project();
        let index = built(&dir);
        fs::write(
            dir.path().join("src/shape.rs"),
            "pub struct Shape;\n\npub fn draw() {}\n",
        )
        .unwrap();
        index
            .reindex_code_file(&dir.path().join("src/shape.rs"))
            .unwrap();
        let cache = NavCache::build(&index);
        let refs = refs_by_text(&cache);
        let area = refs.values().find(|r| r.text.starts_with("area")).unwrap();
        assert_eq!(area.status, RefStatus::Missing);
        assert_eq!(refs["draw"].target.as_ref().unwrap().line, 2);
    }

    #[test]
    fn a_pair_links_only_the_symbol_it_names() {
        let dir = project();
        fs::write(
            dir.path().join(".doctrack/components/pair.md"),
            "---\ntitle: Pair\ntype: component\n---\n\n# Pair\n\n- `area` in `src/shape.rs`\n- see `src/other.rs:2`\n",
        )
        .unwrap();
        let index = built(&dir);
        let linked: Vec<(String, String)> = index
            .symbols_for_note(&dir.path().join(".doctrack/components/pair.md"))
            .into_iter()
            .map(|r| {
                (
                    rel(&index.root, &r.symbol_id.file),
                    r.symbol_id.name.clone(),
                )
            })
            .collect();
        assert!(linked.contains(&("src/shape.rs".into(), "area".into())));
        assert!(
            !linked
                .iter()
                .any(|(f, n)| f == "src/shape.rs" && n != "area"),
            "the pair's path linked the rest of the file: {linked:?}"
        );
        // A 1-based line ref links the symbol on that line only.
        assert!(linked.contains(&("src/other.rs".into(), "moved_here".into())));
        assert!(!linked.contains(&("src/other.rs".into(), "draw".into())));
    }
}
