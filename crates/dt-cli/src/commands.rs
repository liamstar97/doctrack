use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use dt_index::Index;
use dt_index::index::WikilinkResolution;
use dt_index::validate::{IssueSeverity, NoteValidation, validate_note, validate_vault};

/// Summary returned by `doctrack coverage`.
#[derive(Debug, Clone, Serialize)]
pub struct CoverageReport {
    pub vault_exists: bool,
    pub total_notes: usize,
    pub code_files: usize,
    pub verified_links: usize,
    pub fuzzy_links: usize,
    pub linked_notes: usize,
    pub link_coverage_pct: u32,
    pub stale_references: usize,
    /// Code files that no note names by path (in `files:` or an inline path;
    /// a File Registry row alone does not count), and whose symbols no note
    /// mentions either.
    pub undocumented_files: Vec<String>,
    /// Code files that no note names by path, but some note mentions one of
    /// their symbols in backticks. They are not counted as documented: the
    /// note may be about another file that defines the same name.
    pub symbol_only_files: Vec<String>,
    /// File Registry rows that assign files to a feature or component with no note.
    pub registry_rows_without_note: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub migration_notices: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_available: Option<crate::update_check::UpdateNotice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_outdated: Option<crate::update_check::SkillDriftNotice>,
}

/// Result returned by `doctrack validate`.
#[derive(Debug, Clone, Serialize)]
pub struct ValidateReport {
    pub vault_exists: bool,
    pub notes_checked: usize,
    pub error_count: usize,
    pub warning_count: usize,
    #[serde(default)]
    pub hint_count: usize,
    pub results: Vec<NoteValidation>,
}

impl ValidateReport {
    /// True when the exit code should be non-zero under `strict` mode.
    pub fn should_fail(&self, strict: bool) -> bool {
        if self.error_count > 0 {
            return true;
        }
        strict && self.warning_count > 0
    }

    /// Take hints out of the report. `validate` shows them only with `--strict`.
    pub fn drop_hints(&mut self) {
        for res in &mut self.results {
            res.issues.retain(|i| i.severity != IssueSeverity::Hint);
        }
        self.hint_count = 0;
    }
}

/// Entry describing a note affected by changes to a source file.
#[derive(Debug, Clone, Serialize)]
pub struct ImpactEntry {
    pub note_title: String,
    pub note_path: String,
    pub note_type: String,
    pub reason: String,
    pub confidence: String,
}

/// Result returned by `doctrack impact <file>`.
#[derive(Debug, Clone, Serialize)]
pub struct ImpactReport {
    pub file: String,
    pub symbols_found: bool,
    pub impacted: Vec<ImpactEntry>,
}

/// Result returned by `doctrack docs <file>`.
#[derive(Debug, Clone, Serialize)]
pub struct DocsForFileReport {
    pub file: String,
    pub found: bool,
    pub verified: Vec<ImpactEntry>,
    pub fuzzy: Vec<ImpactEntry>,
}

/// Definition site returned by `doctrack resolve <symbol>`.
#[derive(Debug, Clone, Serialize)]
pub struct SymbolLocation {
    pub kind: String,
    pub name: String,
    pub file: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub documented_in: Vec<String>,
    pub indexed: bool,
}

/// Result returned by `doctrack resolve <symbol>`.
#[derive(Debug, Clone, Serialize)]
pub struct ResolveSymbolReport {
    pub symbol: String,
    pub locations: Vec<SymbolLocation>,
}

/// Stale file reference or broken/ambiguous wikilink entry.
#[derive(Debug, Clone, Serialize)]
pub struct StaleEntry {
    pub note_title: String,
    pub note_path: String,
    pub kind: String,
    pub detail: String,
}

/// Result returned by `doctrack stale`.
#[derive(Debug, Clone, Serialize)]
pub struct StaleReport {
    pub vault_exists: bool,
    pub stale_files: Vec<StaleEntry>,
    pub broken_wikilinks: Vec<StaleEntry>,
    pub ambiguous_wikilinks: Vec<StaleEntry>,
}

/// Prioritized stale note in `doctrack refresh`.
#[derive(Debug, Clone, Serialize)]
pub struct RefreshNotePlan {
    pub note_path: String,
    pub note_title: String,
    pub note_type: String,
    pub priority: u32,
    pub priority_label: String,
    pub reasons: Vec<String>,
}

/// Result returned by `doctrack refresh`.
#[derive(Debug, Clone, Serialize)]
pub struct RefreshReport {
    pub vault_exists: bool,
    pub stale_notes: Vec<RefreshNotePlan>,
    pub undocumented_files: Vec<String>,
    pub new_docs: Vec<String>,
    /// Merge conflicts refresh settled because the code matches one side.
    pub conflicts_settled: Vec<crate::resolve::AutoCleared>,
    /// Merge conflicts still open after that.
    pub open_conflicts: usize,
    /// Open conflicts a person should decide.
    pub conflicts_needing_decision: Vec<crate::resolve::DecisionNeeded>,
    /// "A reconcile pass is recommended: ..." when the signal recommends one.
    /// Refresh only passes this on; it never starts a pass.
    pub reconcile_recommendation: Option<String>,
}

/// Search hit returned by `doctrack search <query>`.
#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub kind: String,
    pub score: u32,
    pub title: String,
    pub detail: String,
    pub path: String,
    pub line: Option<u32>,
}

/// Result returned by `doctrack search <query>`.
#[derive(Debug, Clone, Serialize)]
pub struct SearchReport {
    pub query: String,
    pub hits: Vec<SearchHit>,
}

/// Backlink entry returned by `doctrack backlinks <note>`.
#[derive(Debug, Clone, Serialize)]
pub struct BacklinkHit {
    pub source_note: String,
    pub wikilink: String,
}

/// Result returned by `doctrack backlinks <note>`.
#[derive(Debug, Clone, Serialize)]
pub struct BacklinksReport {
    pub target: String,
    pub backlinks: Vec<BacklinkHit>,
}

/// Result returned by `doctrack cache status`.
#[derive(Debug, Clone, Serialize)]
pub struct CacheStatusReport {
    pub vault_exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<dt_index::cache::CacheStatus>,
}

/// Result returned by `doctrack cache clear`.
#[derive(Debug, Clone, Serialize)]
pub struct CacheClearReport {
    pub vault_exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<dt_index::cache::CacheClearResult>,
}

/// Normalize a user-supplied note path to a path inside `vault_root`.
pub fn resolve_note_path(vault_root: &Path, input: &str) -> PathBuf {
    let trimmed = input
        .trim()
        .trim_start_matches("./")
        .trim_start_matches(".doctrack/")
        .trim_start_matches('/');
    let direct = vault_root.join(trimmed);
    if direct.exists() || trimmed.ends_with(".md") {
        direct
    } else {
        vault_root.join(format!("{trimmed}.md"))
    }
}

fn rel_to_vault(vault_root: &Path, path: &Path) -> String {
    path.strip_prefix(vault_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn rel_to_root(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// `doctrack coverage`
pub fn coverage(root: &Path) -> Result<CoverageReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(CoverageReport {
            vault_exists: false,
            total_notes: 0,
            code_files: 0,
            verified_links: 0,
            fuzzy_links: 0,
            linked_notes: 0,
            link_coverage_pct: 0,
            stale_references: 0,
            undocumented_files: Vec::new(),
            symbol_only_files: Vec::new(),
            registry_rows_without_note: 0,
            migration_notices: Vec::new(),
            update_available: None,
            skill_outdated: None,
        });
    }

    let migration_notices = crate::migrate::check_migration_notices(root);
    let update_available = crate::update_check::check_for_update_cached(root);
    let skill_outdated = crate::update_check::check_skill_version_drift(root);
    let index = Index::new(root.to_path_buf(), vault_root);
    index.build()?;

    let total_notes = index.vault_notes.len();
    let code_files = index.code_symbols.len();
    let linked_notes = index
        .doc_to_syms
        .iter()
        .filter(|e| e.value().iter().any(|r| r.confidence.is_verified()))
        .count();
    let verified_links: usize = index
        .sym_to_docs
        .iter()
        .map(|e| {
            e.value()
                .iter()
                .filter(|d| d.confidence.is_verified())
                .count()
        })
        .sum();
    let fuzzy_links: usize = index
        .sym_to_docs
        .iter()
        .map(|e| {
            e.value()
                .iter()
                .filter(|d| !d.confidence.is_verified())
                .count()
        })
        .sum();

    let (undocumented_files, symbol_only_files) = classify_undocumented(root, &index);
    let registry_rows_without_note = registry_rows_without_note(&index);

    let mut stale_references = 0;
    for entry in index.vault_notes.iter() {
        for file_ref in &entry.value().file_refs {
            if index.resolve_file_ref(file_ref).is_empty()
                && index.unchecked_ref(entry.value(), file_ref).is_none()
            {
                stale_references += 1;
            }
        }
    }

    let link_coverage_pct = if total_notes > 0 {
        (linked_notes as f64 / total_notes as f64 * 100.0) as u32
    } else {
        0
    };

    Ok(CoverageReport {
        vault_exists: true,
        total_notes,
        code_files,
        verified_links,
        fuzzy_links,
        linked_notes,
        link_coverage_pct,
        stale_references,
        undocumented_files,
        symbol_only_files,
        registry_rows_without_note,
        migration_notices,
        update_available,
        skill_outdated,
    })
}

/// Every code file that some note names by path, through `files:` or an inline
/// path. A File Registry row alone does not count: it says where a file
/// belongs, not what it does, and the note it points to may not exist.
fn files_named_by_notes(index: &Index) -> HashSet<PathBuf> {
    let mut named = HashSet::new();
    for entry in index.vault_notes.iter() {
        for file_ref in &entry.value().file_refs {
            if file_ref.source == dt_index::vault::FileRefSource::RegistryTable {
                continue;
            }
            let paths = index.resolve_file_ref(file_ref);
            // An ambiguous bare name names no file in particular.
            if paths.len() == 1 {
                named.extend(paths);
            }
        }
    }
    named
}

/// Split code files no note names by path into those with no doc link at all
/// (undocumented) and those a note reaches only by mentioning a symbol name.
fn classify_undocumented(root: &Path, index: &Index) -> (Vec<String>, Vec<String>) {
    let named = files_named_by_notes(index);
    let mut undocumented = Vec::new();
    let mut symbol_only = Vec::new();
    for entry in index.code_symbols.iter() {
        let file = entry.key();
        if named.contains(file) {
            continue;
        }
        let has_symbol_docs = entry
            .value()
            .iter()
            .any(|sym| !index.verified_docs_for_symbol(file, &sym.name).is_empty());
        if has_symbol_docs {
            symbol_only.push(rel_to_root(root, file));
        } else {
            undocumented.push(rel_to_root(root, file));
        }
    }
    undocumented.sort();
    symbol_only.sort();
    (undocumented, symbol_only)
}

/// Count File Registry rows whose feature or component has no note.
fn registry_rows_without_note(index: &Index) -> usize {
    index
        .vault_notes
        .iter()
        .map(|entry| {
            dt_index::validate::missing_registry_names(index, &entry.value().body)
                .iter()
                .map(|(_, _, rows)| rows)
                .sum::<usize>()
        })
        .sum()
}

/// `doctrack validate [<note> | --all]`
pub fn validate(root: &Path, note: Option<&str>) -> Result<ValidateReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(ValidateReport {
            vault_exists: false,
            notes_checked: 0,
            error_count: 0,
            warning_count: 0,
            hint_count: 0,
            results: Vec::new(),
        });
    }

    // A full build, so the symbol checks can see the code. The symbol cache
    // keeps a warm run fast.
    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;

    let results = if let Some(note_arg) = note {
        let note_path = resolve_note_path(&vault_root, note_arg);
        let _ = index.reindex_note(&note_path);
        match validate_note(&index, &note_path) {
            Some(v) => vec![v],
            None => bail!("Note not found in vault: {note_arg}"),
        }
    } else {
        validate_vault(&index)
    };
    let mut results = results;
    for w in crate::resolve::ledger_warnings(root) {
        if let Some(res) = results.iter_mut().find(|r| r.note == w.note) {
            res.issues.push(dt_index::validate::ValidationIssue {
                severity: IssueSeverity::Warning,
                kind: w.kind,
                message: w.message,
                range: None,
            });
        }
    }

    let mut error_count = 0usize;
    let mut warning_count = 0usize;
    let mut hint_count = 0usize;
    for res in &results {
        for issue in &res.issues {
            match issue.severity {
                IssueSeverity::Error => error_count += 1,
                IssueSeverity::Warning => warning_count += 1,
                IssueSeverity::Hint => hint_count += 1,
            }
        }
    }

    Ok(ValidateReport {
        vault_exists: true,
        notes_checked: results.len(),
        error_count,
        warning_count,
        hint_count,
        results,
    })
}

/// `doctrack impact <file>`
pub fn impact(root: &Path, file: &str) -> Result<ImpactReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(ImpactReport {
            file: file.to_string(),
            symbols_found: false,
            impacted: Vec::new(),
        });
    }

    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;

    let abs_path = root.join(file);
    let _ = index.reindex_code_file(&abs_path);

    let symbols_found = index.code_symbols.contains_key(&abs_path);
    let mut impacted: Vec<ImpactEntry> = Vec::new();
    let mut seen = HashSet::new();

    if let Some(symbols) = index.code_symbols.get(&abs_path) {
        for sym in symbols.value() {
            for doc in index.verified_docs_for_symbol(&abs_path, &sym.name) {
                let note_path = rel_to_vault(&vault_root, &doc.note_path);
                let reason = format!("references `{}`", sym.name);
                if seen.insert((note_path.clone(), reason.clone())) {
                    impacted.push(ImpactEntry {
                        note_title: doc.note_title,
                        note_path,
                        note_type: doc.note_type,
                        reason,
                        confidence: doc.confidence.to_string(),
                    });
                }
            }
        }
    }

    for entry in index.vault_notes.iter() {
        let note = entry.value();
        for file_ref in &note.file_refs {
            if !dt_index::vault::ref_matches_path(&file_ref.path, &abs_path) {
                continue;
            }
            let note_path = rel_to_vault(&vault_root, &note.path);
            let reason = format!("has file reference to `{}`", file_ref.path.display());
            if seen.insert((note_path.clone(), reason.clone())) {
                impacted.push(ImpactEntry {
                    note_title: note.title.clone(),
                    note_path,
                    note_type: note.note_type.clone(),
                    reason,
                    confidence: "exact".to_string(),
                });
            }
        }
    }

    Ok(ImpactReport {
        file: file.to_string(),
        symbols_found,
        impacted,
    })
}

/// `doctrack docs <file>`
pub fn docs_for_file(root: &Path, file: &str) -> Result<DocsForFileReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(DocsForFileReport {
            file: file.to_string(),
            found: false,
            verified: Vec::new(),
            fuzzy: Vec::new(),
        });
    }

    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;

    let abs_path = root.join(file);
    let resolved_paths = if abs_path.exists() {
        vec![abs_path]
    } else {
        let filename = Path::new(file)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        index
            .file_lookup
            .get(&filename)
            .map(|p| p.value().clone())
            .unwrap_or_default()
    };

    if resolved_paths.is_empty() {
        return Ok(DocsForFileReport {
            file: file.to_string(),
            found: false,
            verified: Vec::new(),
            fuzzy: Vec::new(),
        });
    }

    let mut verified = Vec::new();
    let mut fuzzy = Vec::new();
    let mut seen_titles = HashSet::new();

    for path in &resolved_paths {
        let _ = index.reindex_code_file(path);
        if let Some(symbols) = index.code_symbols.get(path) {
            for sym in symbols.value() {
                for doc in index.docs_for_symbol(path, &sym.name) {
                    if !seen_titles.insert(doc.note_title.clone()) {
                        continue;
                    }
                    let entry = ImpactEntry {
                        note_title: doc.note_title,
                        note_path: rel_to_vault(&vault_root, &doc.note_path),
                        note_type: doc.note_type,
                        reason: format!("documents `{}` ({}): {}", sym.name, sym.kind, doc.context),
                        confidence: doc.confidence.to_string(),
                    };
                    if doc.confidence.is_verified() {
                        verified.push(entry);
                    } else {
                        fuzzy.push(entry);
                    }
                }
            }
        }

        for entry in index.vault_notes.iter() {
            let note = entry.value();
            for file_ref in &note.file_refs {
                if dt_index::vault::ref_matches_path(&file_ref.path, path)
                    && seen_titles.insert(note.title.clone())
                {
                    verified.push(ImpactEntry {
                        note_title: note.title.clone(),
                        note_path: rel_to_vault(&vault_root, &note.path),
                        note_type: note.note_type.clone(),
                        reason: "references this file directly".to_string(),
                        confidence: "exact".to_string(),
                    });
                }
            }
        }
    }

    let display_rel = resolved_paths
        .first()
        .map(|p| rel_to_root(root, p))
        .unwrap_or_else(|| file.to_string());

    Ok(DocsForFileReport {
        file: display_rel,
        found: true,
        verified,
        fuzzy,
    })
}

/// `doctrack resolve <symbol>`
pub fn resolve_symbol(root: &Path, name: &str) -> Result<ResolveSymbolReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    let index = Index::new(root.to_path_buf(), vault_root);
    index.build()?;

    let mut locations = Vec::new();
    for id in index.definitions_of(name) {
        let Some(symbols) = index.code_symbols.get(&id.file) else {
            continue;
        };
        let rel_path = rel_to_root(root, &id.file);
        for sym in symbols.value().iter().filter(|s| s.name == name) {
            let documented_in: Vec<String> = index
                .verified_docs_for_symbol(&id.file, &sym.name)
                .into_iter()
                .map(|d| d.note_title)
                .collect();
            locations.push(SymbolLocation {
                kind: sym.kind.to_string(),
                name: sym.name.clone(),
                file: rel_path.clone(),
                start_line: Some(sym.start_line + 1),
                end_line: Some(sym.end_line + 1),
                documented_in,
                indexed: true,
            });
        }
    }

    for entry in index.file_lookup.iter() {
        let stem = Path::new(entry.key())
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if stem != name {
            continue;
        }
        for path in entry.value() {
            if index.code_symbols.contains_key(path) {
                continue;
            }
            locations.push(SymbolLocation {
                kind: "file".to_string(),
                name: name.to_string(),
                file: rel_to_root(root, path),
                start_line: None,
                end_line: None,
                documented_in: Vec::new(),
                indexed: false,
            });
        }
    }

    locations.sort_by(|a, b| a.file.cmp(&b.file).then(a.start_line.cmp(&b.start_line)));

    Ok(ResolveSymbolReport {
        symbol: name.to_string(),
        locations,
    })
}

/// `doctrack stale`
pub fn stale(root: &Path) -> Result<StaleReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(StaleReport {
            vault_exists: false,
            stale_files: Vec::new(),
            broken_wikilinks: Vec::new(),
            ambiguous_wikilinks: Vec::new(),
        });
    }

    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build_vault_only()?;

    let mut stale_files = Vec::new();
    let mut broken_wikilinks = Vec::new();
    let mut ambiguous_wikilinks = Vec::new();

    for entry in index.vault_notes.iter() {
        let note = entry.value();
        let note_path = rel_to_vault(&vault_root, &note.path);

        for file_ref in &note.file_refs {
            let resolved = index.resolve_file_ref(file_ref);
            if resolved.is_empty() && index.unchecked_ref(note, file_ref).is_some() {
                continue;
            }
            if resolved.is_empty() {
                stale_files.push(StaleEntry {
                    note_title: note.title.clone(),
                    note_path: note_path.clone(),
                    kind: "stale_file_ref".to_string(),
                    detail: format!("`{}` not found", file_ref.path.display()),
                });
            } else if let Some(line) = file_ref.line {
                for abs in &resolved {
                    if let Ok(content) = std::fs::read_to_string(abs) {
                        let line_count = content.lines().count() as u32;
                        if line > line_count {
                            stale_files.push(StaleEntry {
                                note_title: note.title.clone(),
                                note_path: note_path.clone(),
                                kind: "stale_line_ref".to_string(),
                                detail: format!(
                                    "`{}:{}` exceeds {} lines",
                                    file_ref.path.display(),
                                    line,
                                    line_count
                                ),
                            });
                        }
                    }
                }
            }
        }

        for link in &note.wikilinks {
            match index.resolve_wikilink(link) {
                WikilinkResolution::Resolved(_) => {}
                WikilinkResolution::Ambiguous(paths) => {
                    ambiguous_wikilinks.push(StaleEntry {
                        note_title: note.title.clone(),
                        note_path: note_path.clone(),
                        kind: "ambiguous_wikilink".to_string(),
                        detail: format!("[[{link}]] resolves to {} notes", paths.len()),
                    });
                }
                WikilinkResolution::Broken => {
                    broken_wikilinks.push(StaleEntry {
                        note_title: note.title.clone(),
                        note_path: note_path.clone(),
                        kind: "broken_wikilink".to_string(),
                        detail: format!("[[{link}]] not found"),
                    });
                }
            }
        }
    }

    stale_files.sort_by(|a, b| a.note_path.cmp(&b.note_path).then(a.detail.cmp(&b.detail)));
    broken_wikilinks.sort_by(|a, b| a.note_path.cmp(&b.note_path).then(a.detail.cmp(&b.detail)));
    ambiguous_wikilinks.sort_by(|a, b| a.note_path.cmp(&b.note_path).then(a.detail.cmp(&b.detail)));

    Ok(StaleReport {
        vault_exists: true,
        stale_files,
        broken_wikilinks,
        ambiguous_wikilinks,
    })
}

/// `doctrack refresh`
pub fn refresh(root: &Path) -> Result<RefreshReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(RefreshReport {
            vault_exists: false,
            stale_notes: Vec::new(),
            undocumented_files: Vec::new(),
            new_docs: Vec::new(),
            conflicts_settled: Vec::new(),
            open_conflicts: 0,
            conflicts_needing_decision: Vec::new(),
            reconcile_recommendation: None,
        });
    }

    let mut index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;
    let (conflicts_settled, open_conflicts, conflicts_needing_decision) =
        crate::resolve::refresh_conflicts(root, &index)?;
    if !conflicts_settled.is_empty() {
        // Settling rewrote notes; read the vault again.
        index = Index::new(root.to_path_buf(), vault_root.clone());
        index.build()?;
    }

    let mut stale_notes = Vec::new();
    let mut undocumented_files = Vec::new();

    for entry in index.vault_notes.iter() {
        let note = entry.value();
        let mut reasons = Vec::new();
        let mut priority = 0u32;
        let note_rel = rel_to_vault(&vault_root, &note.path);

        let note_updated = note
            .frontmatter
            .last_updated
            .as_ref()
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());

        for file_ref in &note.file_refs {
            let resolved = index.resolve_file_ref(file_ref);
            if resolved.is_empty() && index.unchecked_ref(note, file_ref).is_some() {
                continue;
            }
            if resolved.is_empty() {
                reasons.push(format!(
                    "Broken ref: `{}` not found",
                    file_ref.path.display()
                ));
                priority += 3;
                continue;
            }

            for abs_path in &resolved {
                if let (Some(note_date), Ok(metadata)) = (note_updated, std::fs::metadata(abs_path))
                    && let Ok(modified) = metadata.modified()
                {
                    let file_date = chrono::DateTime::<chrono::Utc>::from(modified).date_naive();
                    if file_date > note_date {
                        let days_stale = (file_date - note_date).num_days();
                        let rel = rel_to_root(root, abs_path);
                        reasons.push(format!(
                            "Code newer: `{rel}` modified {days_stale} day(s) after note was last updated"
                        ));
                        priority += if days_stale > 30 {
                            3
                        } else if days_stale > 7 {
                            2
                        } else {
                            1
                        };
                    }
                }

                if let Some(symbols) = index.code_symbols.get(abs_path) {
                    let mut missing_symbols = Vec::new();
                    for sym in symbols.value() {
                        if !dt_index::vault::mentions_identifier(&note.body, &sym.name) {
                            missing_symbols.push(format!("`{}`", sym.name));
                        }
                    }
                    if !missing_symbols.is_empty() && missing_symbols.len() <= 10 {
                        let rel = rel_to_root(root, abs_path);
                        reasons.push(format!(
                            "Undocumented symbols in `{rel}`: {}",
                            missing_symbols.join(", ")
                        ));
                        priority += 1;
                    }
                }
            }
        }

        for link in &note.wikilinks {
            match index.resolve_wikilink(link) {
                WikilinkResolution::Resolved(_) => {}
                WikilinkResolution::Ambiguous(paths) => {
                    reasons.push(format!(
                        "Ambiguous wikilink: [[{link}]] ({} matches)",
                        paths.len()
                    ));
                    priority += 1;
                }
                WikilinkResolution::Broken => {
                    reasons.push(format!("Broken wikilink: [[{link}]]"));
                    priority += 1;
                }
            }
        }

        if note.frontmatter.last_updated.is_none() && !note.file_refs.is_empty() {
            reasons.push("Missing `last_updated` frontmatter — can't track staleness".to_string());
            priority += 1;
        }

        if !reasons.is_empty() {
            let priority_label = match priority {
                0..=2 => "LOW",
                3..=4 => "MEDIUM",
                _ => "HIGH",
            }
            .to_string();
            stale_notes.push(RefreshNotePlan {
                note_path: note_rel,
                note_title: note.title.clone(),
                note_type: note.note_type.clone(),
                priority,
                priority_label,
                reasons,
            });
        }
    }

    let (undocumented, symbol_only) = classify_undocumented(root, &index);
    undocumented_files.extend(undocumented);
    undocumented_files.extend(symbol_only);
    undocumented_files.sort();

    let new_docs = find_unimported_docs(root, &index);
    stale_notes.sort_by_key(|n| std::cmp::Reverse(n.priority));

    Ok(RefreshReport {
        vault_exists: true,
        stale_notes,
        undocumented_files,
        new_docs,
        conflicts_settled,
        open_conflicts,
        conflicts_needing_decision,
        reconcile_recommendation: crate::reconcile::signal(root)
            .ok()
            .and_then(|s| crate::reconcile::signal_line(&s)),
    })
}

fn find_unimported_docs(root: &Path, index: &Index) -> Vec<String> {
    let mut imported_paths = HashSet::new();
    for entry in index.vault_notes.iter() {
        let note = entry.value();
        for file_ref in &note.file_refs {
            imported_paths.insert(file_ref.path.to_string_lossy().replace('\\', "/"));
        }
        for line in note.body.lines() {
            let trimmed = line.trim();
            if let Some(path) = trimmed.strip_prefix("original_path:") {
                imported_paths.insert(path.trim().to_string());
            }
        }
        // Check raw file frontmatter for `original_path:` as well, because
        // `note.body` omits YAML frontmatter.
        if let Ok(raw) = std::fs::read_to_string(&note.path) {
            for line in raw.lines() {
                let trimmed = line.trim();
                if let Some(path) = trimmed.strip_prefix("original_path:") {
                    imported_paths
                        .insert(path.trim().trim_matches('"').trim_matches('\'').to_string());
                }
            }
        }
    }

    let skip_dirs = [
        "target",
        "node_modules",
        ".git",
        ".doctrack",
        ".idea",
        ".vscode",
        "build",
        "dist",
        "out",
        "__pycache__",
        ".gradle",
        "vendor",
        ".next",
        ".claude",
        ".agents",
        ".gemini",
        ".cursor",
        ".codex",
        ".github",
    ];

    let mut new_docs = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_dir() {
                return !skip_dirs.contains(&name.as_ref()) && !name.starts_with('.');
            }
            true
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let filename = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();

        // Standard agent instruction files are managed by harness config / init,
        // not imported as reference material.
        if matches!(
            filename.to_ascii_uppercase().as_str(),
            "AGENTS.MD" | "CLAUDE.MD" | "GEMINI.MD"
        ) {
            continue;
        }

        let is_doc = ext == "md"
            || filename.eq_ignore_ascii_case("README")
            || filename.eq_ignore_ascii_case("CHANGELOG")
            || filename.eq_ignore_ascii_case("CONTRIBUTING");

        if !is_doc {
            continue;
        }

        let rel = rel_to_root(root, path);
        if imported_paths.contains(&rel) || imported_paths.contains(&filename) {
            continue;
        }

        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let already_in_vault = index.vault_notes.iter().any(|e| {
            let title = &e.value().title;
            title.eq_ignore_ascii_case(&stem) || title.eq_ignore_ascii_case(&filename)
        });
        if already_in_vault {
            continue;
        }

        new_docs.push(rel);
    }
    new_docs.sort();
    new_docs
}

/// `doctrack search <query>` — searches note titles, summaries, tags, body lines, and code symbols.
pub fn search(root: &Path, query: &str) -> Result<SearchReport> {
    use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
    use nucleo_matcher::{Config, Matcher};

    let vault_root = dt_index::vault_location::vault_root(root);
    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build()?;

    let mut matcher = Matcher::new(Config::DEFAULT);
    let tokens: Vec<&str> = query.split_whitespace().collect();
    let patterns: Vec<Pattern> = tokens
        .iter()
        .map(|t| Pattern::parse(t, CaseMatching::Ignore, Normalization::Smart))
        .collect();
    let combined = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);

    let mut hits = Vec::new();

    for entry in index.vault_notes.iter() {
        let note = entry.value();
        let meta_haystack = format!(
            "{} {} {}",
            note.title,
            note.summary,
            note.frontmatter.tags.join(" ")
        );
        let meta_score = multi_token_score(&meta_haystack, &patterns, &combined, &mut matcher);

        // Also scan full note body lines so body-only terms are searchable without mcpvault.
        let mut best_line_score = 0u32;
        let mut best_line: Option<(u32, String)> = None;
        for (idx, line) in note.body.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let s = multi_token_score(trimmed, &patterns, &combined, &mut matcher);
            if s > best_line_score {
                best_line_score = s;
                best_line = Some(((idx + 1) as u32, truncate_excerpt(trimmed, 120)));
            }
        }

        let score = meta_score.max(best_line_score);
        if score > 0 {
            let note_rel = rel_to_vault(&vault_root, &note.path);
            let detail = if best_line_score > meta_score
                && let Some((ln, excerpt)) = best_line
            {
                format!("[{}] L{}: {}", note.note_type, ln, excerpt)
            } else {
                format!("[{}] {}", note.note_type, note.summary)
            };
            hits.push(SearchHit {
                kind: "note".to_string(),
                score,
                title: note.title.clone(),
                detail,
                path: note_rel,
                line: None,
            });
        }
    }

    for entry in index.code_symbols.iter() {
        let file = entry.key();
        let rel = rel_to_root(root, file);
        for sym in entry.value() {
            let searchable = format!("{} {}", sym.name, rel);
            let score = multi_token_score(&searchable, &patterns, &combined, &mut matcher);
            if score > 0 {
                hits.push(SearchHit {
                    kind: "symbol".to_string(),
                    score,
                    title: sym.name.clone(),
                    detail: format!("{} in `{}` L{}", sym.kind, rel, sym.start_line + 1),
                    path: rel.clone(),
                    line: Some(sym.start_line + 1),
                });
            }
        }
    }

    hits.sort_by_key(|h| std::cmp::Reverse(h.score));
    hits.truncate(20);

    Ok(SearchReport {
        query: query.to_string(),
        hits,
    })
}

/// `doctrack backlinks <note>`
pub fn backlinks(root: &Path, target_arg: &str) -> Result<BacklinksReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        bail!("No .doctrack/ vault found at {}", vault_root.display());
    }

    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build_vault_only()?;

    let target_path = resolve_note_path(&vault_root, target_arg);
    if !index.vault_notes.contains_key(&target_path) {
        bail!("Note not found in vault: {target_arg}");
    }

    let raw = index.backlinks_for_note(&target_path);
    let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
    for (src, link) in raw {
        grouped
            .entry(rel_to_vault(&vault_root, &src))
            .or_default()
            .push(link);
    }

    let mut items: Vec<BacklinkHit> = grouped
        .into_iter()
        .flat_map(|(source_note, links)| {
            links.into_iter().map(move |wikilink| BacklinkHit {
                source_note: source_note.clone(),
                wikilink,
            })
        })
        .collect();
    items.sort_by(|a, b| {
        a.source_note
            .cmp(&b.source_note)
            .then(a.wikilink.cmp(&b.wikilink))
    });

    Ok(BacklinksReport {
        target: rel_to_vault(&vault_root, &target_path),
        backlinks: items,
    })
}

/// Options for `doctrack update`.
#[derive(Debug, Clone, Default)]
pub struct UpdateOptions {
    pub no_lsp: bool,
    pub from_source: bool,
    pub version: Option<String>,
    pub bin_dir: Option<PathBuf>,
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn current_release_target() -> Option<&'static str> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Some("aarch64-apple-darwin")
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        Some("x86_64-apple-darwin")
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]
    {
        Some("x86_64-unknown-linux-gnu")
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64", target_env = "gnu"))]
    {
        Some("aarch64-unknown-linux-gnu")
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    {
        Some("x86_64-pc-windows-msvc")
    }
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"),
        all(target_os = "linux", target_arch = "aarch64", target_env = "gnu"),
        all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"),
    )))]
    {
        None
    }
}

fn is_cargo_target_dir(dir: &Path) -> bool {
    let is_profile = matches!(
        dir.file_name().and_then(|s| s.to_str()),
        Some("release" | "debug")
    );
    is_profile
        && dir
            .ancestors()
            .take(3)
            .any(|a| a.file_name().and_then(|s| s.to_str()) == Some("target"))
}

fn default_local_bin_dir() -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .context("could not determine home directory for default ~/.local/bin")?;
    Ok(home.join(".local").join("bin"))
}

fn resolve_update_bin_dir(override_dir: Option<&Path>) -> Result<PathBuf> {
    if let Some(dir) = override_dir {
        return Ok(dir.to_path_buf());
    }
    if let Some(env_dir) = std::env::var_os("DOCTRACK_INSTALL_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(env_dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        if is_cargo_target_dir(parent) {
            let fallback = default_local_bin_dir()?;
            println!(
                "Note: running from build directory ({}); installing into {}",
                parent.display(),
                fallback.display()
            );
            return Ok(fallback);
        }
        return Ok(parent.to_path_buf());
    }
    default_local_bin_dir()
}

fn normalize_release_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('v') {
        trimmed.to_string()
    } else {
        format!("v{trimmed}")
    }
}

fn expected_sha256_for_archive(checksums: &str, archive_name: &str) -> Option<String> {
    for line in checksums.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file_part) = parts.next() else {
            continue;
        };
        let clean = file_part.trim_start_matches('*');
        if clean == archive_name || clean.ends_with(&format!("/{archive_name}")) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn print_post_update_next_steps() {
    println!("Next steps:");
    println!("  1. Refresh skill files: doctrack install-skill   (or `--global`)");
    println!("  2. Check repo schema:   doctrack migrate --check");
    println!("  3. Verify vault notes:  doctrack validate --all --strict");
}

fn run_cargo_update(no_lsp: bool) -> Result<()> {
    let repo = "https://github.com/Imminent-Latency/doctrack.git";

    println!("Installing doctrack (dt-cli) from source via cargo...");
    let cli_status = std::process::Command::new("cargo")
        .args(["install", "--git", repo, "doctrack", "--force"])
        .status()
        .context("running cargo install for doctrack")?;

    let lsp_ok = if no_lsp {
        true
    } else {
        println!("\nInstalling doctrack-lsp (dt-lsp) from source via cargo...");
        let lsp_status = std::process::Command::new("cargo")
            .args(["install", "--git", repo, "dt-lsp", "--force"])
            .status()
            .context("running cargo install for dt-lsp")?;
        lsp_status.success()
    };

    println!();
    if cli_status.success() && lsp_ok {
        crate::update_check::record_installed_version(env!("CARGO_PKG_VERSION"));
        println!("Updated doctrack from source successfully.");
        if !no_lsp {
            println!("Restart your editor for doctrack-lsp changes to take effect.");
        }
        print_post_update_next_steps();
        Ok(())
    } else {
        bail!("One or more cargo installations failed — check output above.")
    }
}

#[cfg(unix)]
fn resolve_latest_tag_unix(base_url: &str) -> Result<String> {
    let latest_url = format!("{base_url}/latest");
    let out = std::process::Command::new("curl")
        .args([
            "-fsSLI",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
            &latest_url,
        ])
        .output()
        .context("invoking curl to resolve latest release tag")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("failed to resolve {latest_url}: {}", stderr.trim());
    }
    let final_url = String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches('/')
        .to_string();
    let (_, tag) = final_url
        .rsplit_once("/tag/")
        .filter(|(_, t)| !t.is_empty() && !t.contains('/'))
        .with_context(|| format!("could not extract release tag from URL `{final_url}`"))?;
    Ok(tag.to_string())
}

#[cfg(unix)]
fn curl_download(url: &str, dest: &Path) -> Result<()> {
    let status = std::process::Command::new("curl")
        .args(["-fsSL", url, "-o"])
        .arg(dest)
        .status()
        .with_context(|| format!("running curl for {url}"))?;
    if !status.success() {
        bail!("download failed for {url}");
    }
    Ok(())
}

#[cfg(unix)]
fn sha256_file_unix(path: &Path) -> Result<String> {
    for (cmd, args) in [("sha256sum", vec![]), ("shasum", vec!["-a", "256"])] {
        if let Ok(out) = std::process::Command::new(cmd)
            .args(&args)
            .arg(path)
            .output()
            && out.status.success()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(hex) = text.split_whitespace().next() {
                return Ok(hex.to_ascii_lowercase());
            }
        }
    }
    bail!("neither `sha256sum` nor `shasum` was found on PATH to verify release checksum")
}

#[cfg(unix)]
fn atomic_install_unix(src: &Path, dest: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let parent = dest.parent().context("destination has no parent")?;
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .context("invalid binary name")?;
    let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
    std::fs::copy(src, &tmp).with_context(|| format!("copying {}", src.display()))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("chmod 755 {}", tmp.display()))?;
    std::fs::rename(&tmp, dest)
        .with_context(|| format!("moving {} into {}", tmp.display(), dest.display()))?;
    Ok(())
}

#[cfg(unix)]
fn run_prebuilt_update(opts: &UpdateOptions) -> Result<()> {
    let target = current_release_target()
        .context("no prebuilt release archive is published for this OS/architecture")?;
    let bin_dir = resolve_update_bin_dir(opts.bin_dir.as_deref())?;
    let base_url = std::env::var("DOCTRACK_RELEASE_BASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://github.com/Imminent-Latency/doctrack/releases".to_string());
    let base_url = base_url.trim_end_matches('/');

    let tag = match &opts.version {
        Some(v) => normalize_release_tag(v),
        None => resolve_latest_tag_unix(base_url)?,
    };

    let folder_name = format!("doctrack-{tag}-{target}");
    let archive_name = format!("{folder_name}.tar.gz");
    let archive_url = format!("{base_url}/download/{tag}/{archive_name}");
    let checksums_url = format!("{base_url}/download/{tag}/checksums.txt");

    let work_dir = std::env::temp_dir().join(format!("doctrack-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir)?;
    let _guard = TempDirGuard(work_dir.clone());

    let archive_path = work_dir.join(&archive_name);
    let checksums_path = work_dir.join("checksums.txt");

    println!("Downloading {archive_name} ({tag})...");
    curl_download(&archive_url, &archive_path)?;
    curl_download(&checksums_url, &checksums_path)?;

    let checksums =
        std::fs::read_to_string(&checksums_path).context("reading downloaded checksums.txt")?;
    let expected = expected_sha256_for_archive(&checksums, &archive_name)
        .with_context(|| format!("`{archive_name}` not listed in checksums.txt"))?;
    let actual = sha256_file_unix(&archive_path)?;
    if expected != actual {
        bail!("SHA256 mismatch for {archive_name}: expected {expected}, got {actual}");
    }

    let extract_dir = work_dir.join("extracted");
    std::fs::create_dir_all(&extract_dir)?;
    let tar_status = std::process::Command::new("tar")
        .args(["-xzf"])
        .arg(&archive_path)
        .arg("-C")
        .arg(&extract_dir)
        .status()
        .context("running tar to extract release archive")?;
    if !tar_status.success() {
        bail!("failed to extract {archive_name}");
    }

    let pkg_dir = extract_dir.join(&folder_name);
    atomic_install_unix(&pkg_dir.join("doctrack"), &bin_dir.join("doctrack"))?;
    if !opts.no_lsp {
        atomic_install_unix(&pkg_dir.join("doctrack-lsp"), &bin_dir.join("doctrack-lsp"))?;
    }

    crate::update_check::record_installed_version(&tag);
    println!(
        "\nUpdated doctrack{} to {tag} in {}.",
        if opts.no_lsp { "" } else { " and doctrack-lsp" },
        bin_dir.display()
    );
    if !opts.no_lsp {
        println!("Restart your editor for doctrack-lsp changes to take effect.");
    }
    print_post_update_next_steps();
    Ok(())
}

#[cfg(windows)]
fn run_prebuilt_update(opts: &UpdateOptions) -> Result<()> {
    let target = current_release_target()
        .context("no prebuilt release archive is published for this OS/architecture")?;
    let bin_dir = resolve_update_bin_dir(opts.bin_dir.as_deref())?;
    let base_url = std::env::var("DOCTRACK_RELEASE_BASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://github.com/Imminent-Latency/doctrack/releases".to_string());
    let base_url = base_url.trim_end_matches('/').to_string();

    let tag = match &opts.version {
        Some(v) => normalize_release_tag(v),
        None => {
            let ps_script = format!(
                "$r = Invoke-WebRequest -UseBasicParsing -Uri '{base_url}/latest' -MaximumRedirection 5; $r.BaseResponse.ResponseUri.AbsoluteUri"
            );
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_script])
                .output()
                .context("invoking PowerShell to resolve latest release tag")?;
            if !out.status.success() {
                bail!("failed to resolve {base_url}/latest");
            }
            let final_url = String::from_utf8_lossy(&out.stdout).trim().to_string();
            final_url
                .rsplit("/tag/")
                .next()
                .filter(|t| !t.is_empty() && !t.contains('/'))
                .with_context(|| format!("could not extract release tag from URL `{final_url}`"))?
                .to_string()
        }
    };

    let folder_name = format!("doctrack-{tag}-{target}");
    let archive_name = format!("{folder_name}.zip");
    let archive_url = format!("{base_url}/download/{tag}/{archive_name}");
    let checksums_url = format!("{base_url}/download/{tag}/checksums.txt");

    let work_dir = std::env::temp_dir().join(format!("doctrack-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir)?;
    let _guard = TempDirGuard(work_dir.clone());

    let archive_path = work_dir.join(&archive_name);
    let checksums_path = work_dir.join("checksums.txt");
    let extract_dir = work_dir.join("extracted");

    let ps_download = format!(
        "Invoke-WebRequest -UseBasicParsing -Uri '{archive_url}' -OutFile '{}'; Invoke-WebRequest -UseBasicParsing -Uri '{checksums_url}' -OutFile '{}'",
        archive_path.display(),
        checksums_path.display()
    );
    let dl_status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_download])
        .status()
        .context("downloading release archive via PowerShell")?;
    if !dl_status.success() {
        bail!("failed to download {archive_url}");
    }

    let checksums = std::fs::read_to_string(&checksums_path)?;
    let expected = expected_sha256_for_archive(&checksums, &archive_name)
        .with_context(|| format!("`{archive_name}` not listed in checksums.txt"))?;
    let hash_out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "(Get-FileHash -Algorithm SHA256 '{}').Hash",
                archive_path.display()
            ),
        ])
        .output()?;
    let actual = String::from_utf8_lossy(&hash_out.stdout)
        .trim()
        .to_ascii_lowercase();
    if expected != actual {
        bail!("SHA256 mismatch for {archive_name}: expected {expected}, got {actual}");
    }

    std::fs::create_dir_all(&extract_dir)?;
    let expand_status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                archive_path.display(),
                extract_dir.display()
            ),
        ])
        .status()?;
    if !expand_status.success() {
        bail!("failed to extract {archive_name}");
    }

    std::fs::create_dir_all(&bin_dir)?;
    let pkg_dir = extract_dir.join(&folder_name);
    let bins: &[&str] = if opts.no_lsp {
        &["doctrack.exe"]
    } else {
        &["doctrack.exe", "doctrack-lsp.exe"]
    };
    for bin in bins {
        let dest = bin_dir.join(bin);
        let old = bin_dir.join(format!("{bin}.old"));
        let _ = std::fs::remove_file(&old);
        if dest.exists() {
            let _ = std::fs::rename(&dest, &old);
        }
        std::fs::copy(pkg_dir.join(bin), &dest)?;
    }

    crate::update_check::record_installed_version(&tag);
    println!(
        "\nUpdated doctrack{} to {tag} in {}.",
        if opts.no_lsp { "" } else { " and doctrack-lsp" },
        bin_dir.display()
    );
    print_post_update_next_steps();
    Ok(())
}

/// `doctrack update`
pub fn run_update(version_banner: &str, opts: UpdateOptions) -> Result<()> {
    println!("{version_banner}");

    let force_cargo = opts.from_source
        || std::env::var("DOCTRACK_UPDATE_METHOD").ok().as_deref() == Some("cargo");
    if force_cargo {
        return run_cargo_update(opts.no_lsp);
    }

    match run_prebuilt_update(&opts) {
        Ok(()) => Ok(()),
        Err(err) => {
            if opts.version.is_none()
                && std::process::Command::new("cargo")
                    .arg("--version")
                    .output()
                    .is_ok_and(|o| o.status.success())
            {
                eprintln!(
                    "Prebuilt release update unavailable ({err}); falling back to cargo...\n"
                );
                return run_cargo_update(opts.no_lsp);
            }
            Err(err).context(
                "prebuilt update failed; try `npx github:Imminent-Latency/doctrack` or install.sh",
            )
        }
    }
}

fn truncate_excerpt(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let prefix: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{prefix}...")
    }
}

fn multi_token_score(
    haystack: &str,
    token_patterns: &[nucleo_matcher::pattern::Pattern],
    combined: &nucleo_matcher::pattern::Pattern,
    matcher: &mut nucleo_matcher::Matcher,
) -> u32 {
    let threshold = 20u32;

    let mut buf = Vec::new();
    let combined_score = combined
        .score(nucleo_matcher::Utf32Str::new(haystack, &mut buf), matcher)
        .unwrap_or(0);

    if token_patterns.len() <= 1 {
        return if combined_score > threshold {
            combined_score
        } else {
            0
        };
    }

    let mut total = 0u32;
    let mut all_matched = true;
    for pattern in token_patterns {
        let mut buf = Vec::new();
        if let Some(score) =
            pattern.score(nucleo_matcher::Utf32Str::new(haystack, &mut buf), matcher)
        {
            if score > threshold {
                total = total.saturating_add(score);
            } else {
                all_matched = false;
                break;
            }
        } else {
            all_matched = false;
            break;
        }
    }

    let multi_score = if all_matched { total } else { 0 };

    multi_score.max(if combined_score > threshold {
        combined_score
    } else {
        0
    })
}

// --- Human-readable formatting ---

pub fn format_coverage(r: &CoverageReport) -> String {
    if !r.vault_exists {
        return "No .doctrack/ vault found in this directory.".to_string();
    }
    // The first line is what a session-start hook shows, so it carries every
    // gap count: a percentage of notes alone never drops when code goes undocumented.
    let mut out = format!(
        "Doctrack: {} notes, {} code files ({} undocumented, {} named only by a symbol), {} links ({} fuzzy), {}% of notes link to code, {} stale ref(s)",
        r.total_notes,
        r.code_files,
        r.undocumented_files.len(),
        r.symbol_only_files.len(),
        r.verified_links,
        r.fuzzy_links,
        r.link_coverage_pct,
        r.stale_references
    );
    if r.registry_rows_without_note > 0 {
        out.push_str(&format!(
            ", {} registry row(s) name a missing note (see `doctrack validate --all`)",
            r.registry_rows_without_note
        ));
    }
    if !r.undocumented_files.is_empty() {
        out.push_str(&format!(
            "\n\nUndocumented code files ({}):\n",
            r.undocumented_files.len()
        ));
        for (i, f) in r.undocumented_files.iter().take(20).enumerate() {
            out.push_str(&format!("  {}. `{}`\n", i + 1, f));
        }
        if r.undocumented_files.len() > 20 {
            out.push_str(&format!(
                "  ... and {} more\n",
                r.undocumented_files.len() - 20
            ));
        }
    }
    if !r.symbol_only_files.is_empty() {
        out.push_str(&format!(
            "\nNamed only by a symbol ({}): no note names these files; a note mentions a name they define, which may belong to another file:\n",
            r.symbol_only_files.len()
        ));
        for (i, f) in r.symbol_only_files.iter().take(10).enumerate() {
            out.push_str(&format!("  {}. `{}`\n", i + 1, f));
        }
        if r.symbol_only_files.len() > 10 {
            out.push_str(&format!(
                "  ... and {} more\n",
                r.symbol_only_files.len() - 10
            ));
        }
    }
    if !r.migration_notices.is_empty() {
        out.push_str(&format!(
            "\nMigration needed: {}\n  Run `doctrack migrate --dry-run` to preview (or `doctrack migrate --harness-only` if active branches exist).\n",
            r.migration_notices.join("; ")
        ));
    }
    if let Some(upd) = &r.update_available {
        out.push_str(&format!(
            "\nUpdate available: doctrack {} → {}\n  Recommended upgrade flow:\n",
            upd.current_version, upd.latest_version
        ));
        for (i, step) in upd.recommended_flow.iter().enumerate() {
            out.push_str(&format!("    {}. {step}\n", i + 1));
        }
    }
    if let Some(drift) = &r.skill_outdated {
        out.push_str(&format!(
            "\nSkill outdated: installed v{} ({}: {}) < CLI v{}\n  Run `{}` to sync the Agent Skill with this CLI version.\n",
            drift.installed_version,
            drift.scope,
            drift.skill_path,
            drift.cli_version,
            drift.fix_command
        ));
    }
    out
}

pub fn format_validate(r: &ValidateReport) -> String {
    if !r.vault_exists {
        return "No .doctrack/ vault found in this directory.".to_string();
    }
    let mut lines = Vec::new();
    for res in &r.results {
        if res.issues.is_empty() {
            continue;
        }
        lines.push(format!(
            "Doctrack: {} has {} issue(s):",
            res.note,
            res.issues.len()
        ));
        for issue in &res.issues {
            let sev = match issue.severity {
                IssueSeverity::Error => "error",
                IssueSeverity::Warning => "warn",
                IssueSeverity::Hint => "hint",
            };
            lines.push(format!("  - [{sev}] {}", issue.message));
        }
    }
    if lines.is_empty() {
        format!(
            "OK: {} note(s) checked — 0 errors, 0 warnings.",
            r.notes_checked
        )
    } else {
        let hints = if r.hint_count > 0 {
            format!(", {} hint(s)", r.hint_count)
        } else {
            String::new()
        };
        lines.push(format!(
            "\nSummary: {} note(s) checked, {} error(s), {} warning(s){hints}.",
            r.notes_checked, r.error_count, r.warning_count
        ));
        lines.join("\n")
    }
}

pub fn format_impact(r: &ImpactReport) -> String {
    if r.impacted.is_empty() {
        if !r.symbols_found {
            return format!(
                "No indexed symbols or vault references found for `{}`.",
                r.file
            );
        }
        return format!(
            "No vault notes reference `{}` — no documentation impact.",
            r.file
        );
    }
    let mut out = format!(
        "Doctrack: changes to `{}` may affect {} vault note(s):\n",
        r.file,
        r.impacted.len()
    );
    for entry in &r.impacted {
        out.push_str(&format!(
            "  - {} [{}] ({}) {}\n",
            entry.note_title, entry.note_type, entry.note_path, entry.reason
        ));
    }
    out
}

pub fn format_docs(r: &DocsForFileReport) -> String {
    if !r.found {
        return format!("File `{}` not found in project.", r.file);
    }
    let mut out = if r.verified.is_empty() {
        format!(
            "No documentation found for `{}`. Consider creating a vault note for it.",
            r.file
        )
    } else {
        let mut s = format!("Documentation for `{}`:\n\n", r.file);
        for item in &r.verified {
            s.push_str(&format!(
                "- **{}** [{}] (`{}`) — {}\n",
                item.note_title, item.note_type, item.note_path, item.reason
            ));
        }
        s
    };

    if !r.fuzzy.is_empty() {
        out.push_str(
            "\nPossibly related (fuzzy title match — verify before relying on these):\n\n",
        );
        for item in &r.fuzzy {
            out.push_str(&format!(
                "- **{}** [{}] (`{}`) — {}\n",
                item.note_title, item.note_type, item.note_path, item.reason
            ));
        }
    }
    out
}

pub fn format_resolve(r: &ResolveSymbolReport) -> String {
    if r.locations.is_empty() {
        return format!("Symbol `{}` not found in indexed code files.", r.symbol);
    }
    let mut out = format!("Found `{}`:\n\n", r.symbol);
    for loc in &r.locations {
        if let (Some(s), Some(e)) = (loc.start_line, loc.end_line) {
            let doc_info = if loc.documented_in.is_empty() {
                "no documentation".to_string()
            } else {
                format!("documented in: {}", loc.documented_in.join(", "))
            };
            out.push_str(&format!(
                "- {} `{}` at `{}` (L{}-L{}) — {}\n",
                loc.kind, loc.name, loc.file, s, e, doc_info
            ));
        } else {
            out.push_str(&format!("- file `{}` (not yet symbol-indexed)\n", loc.file));
        }
    }
    out
}

pub fn format_stale(r: &StaleReport) -> String {
    if !r.vault_exists {
        return "No .doctrack/ vault found in this directory.".to_string();
    }
    if r.stale_files.is_empty() && r.broken_wikilinks.is_empty() && r.ambiguous_wikilinks.is_empty()
    {
        return "No stale references or broken wikilinks found.".to_string();
    }
    let mut out = String::new();
    if !r.stale_files.is_empty() {
        out.push_str(&format!(
            "### Stale file references ({})\n\n",
            r.stale_files.len()
        ));
        for e in &r.stale_files {
            out.push_str(&format!(
                "- **{}** (`{}`): {}\n",
                e.note_title, e.note_path, e.detail
            ));
        }
    }
    if !r.broken_wikilinks.is_empty() {
        out.push_str(&format!(
            "\n### Broken wikilinks ({})\n\n",
            r.broken_wikilinks.len()
        ));
        for e in &r.broken_wikilinks {
            out.push_str(&format!(
                "- **{}** (`{}`): {}\n",
                e.note_title, e.note_path, e.detail
            ));
        }
    }
    if !r.ambiguous_wikilinks.is_empty() {
        out.push_str(&format!(
            "\n### Ambiguous wikilinks ({})\n\n",
            r.ambiguous_wikilinks.len()
        ));
        for e in &r.ambiguous_wikilinks {
            out.push_str(&format!(
                "- **{}** (`{}`): {}\n",
                e.note_title, e.note_path, e.detail
            ));
        }
    }
    out
}

pub fn format_refresh(r: &RefreshReport) -> String {
    if !r.vault_exists {
        return "No .doctrack/ vault found in this directory.".to_string();
    }
    let mut conflicts = String::new();
    for c in &r.conflicts_settled {
        conflicts.push_str(&format!(
            "- Settled {} ({}) in `{}` with {}: {}\n",
            c.id,
            dt_index::conflict::part_title(&c.part),
            c.note,
            c.kept,
            c.reason
        ));
    }
    for d in &r.conflicts_needing_decision {
        conflicts.push_str(&format!(
            "- NEEDS A DECISION: {} ({}) in `{}`, open {} day(s) with {} attempt(s)\n",
            d.id,
            dt_index::conflict::part_title(&d.part),
            d.note,
            d.age_days,
            d.attempts
        ));
    }
    if r.open_conflicts > 0 {
        conflicts.push_str(&format!(
            "- {} merge conflict(s) still open. Run `doctrack resolve --list`.\n",
            r.open_conflicts
        ));
    }
    if r.stale_notes.is_empty() && r.undocumented_files.is_empty() && r.new_docs.is_empty() {
        let mut out = if conflicts.is_empty() {
            "All documentation is up to date. No refresh needed.".to_string()
        } else {
            format!("## Merge conflicts\n\n{}", conflicts.trim_end())
        };
        if let Some(line) = &r.reconcile_recommendation {
            out.push_str(&format!("\n\n{line}"));
        }
        return out;
    }

    let mut out = String::from("## Documentation Refresh Plan\n\n");
    if !conflicts.is_empty() {
        out.push_str("### Merge conflicts\n\n");
        out.push_str(&conflicts);
        out.push('\n');
    }
    if !r.stale_notes.is_empty() {
        out.push_str(&format!(
            "### Stale notes ({} need updating)\n\n",
            r.stale_notes.len()
        ));
        for (i, note) in r.stale_notes.iter().enumerate() {
            out.push_str(&format!(
                "**{}. {} [{}]** — `{}` (priority: {})\n",
                i + 1,
                note.note_title,
                note.note_type,
                note.note_path,
                note.priority_label
            ));
            for reason in &note.reasons {
                out.push_str(&format!("   - {reason}\n"));
            }
            out.push('\n');
        }
    }

    if !r.undocumented_files.is_empty() {
        out.push_str(&format!(
            "### Undocumented code files ({})\n\n",
            r.undocumented_files.len()
        ));
        for (i, file) in r.undocumented_files.iter().take(20).enumerate() {
            out.push_str(&format!("{}. `{}`\n", i + 1, file));
        }
        if r.undocumented_files.len() > 20 {
            out.push_str(&format!(
                "... and {} more\n",
                r.undocumented_files.len() - 20
            ));
        }
    }

    if !r.new_docs.is_empty() {
        out.push_str(&format!(
            "\n### New docs not yet imported ({})\n\n",
            r.new_docs.len()
        ));
        for (i, file) in r.new_docs.iter().take(20).enumerate() {
            out.push_str(&format!("{}. `{}`\n", i + 1, file));
        }
        if r.new_docs.len() > 20 {
            out.push_str(&format!("... and {} more\n", r.new_docs.len() - 20));
        }
    }

    if let Some(line) = &r.reconcile_recommendation {
        out.push_str(&format!("\n### Reconcile\n\n{line}\n"));
    }
    out.push_str(
        "\n---\nRun `doctrack refresh` again after updating to verify all issues are resolved.",
    );
    out
}

pub fn format_search(r: &SearchReport) -> String {
    if r.hits.is_empty() {
        return format!("No results found for `{}`.", r.query);
    }
    let mut out = format!("Search results for `{}`:\n\n", r.query);
    for hit in &r.hits {
        out.push_str(&format!(
            "- **{}**: `{}` ({}) — {} (score: {})\n",
            hit.kind, hit.title, hit.path, hit.detail, hit.score
        ));
    }
    out
}

pub fn format_backlinks(r: &BacklinksReport) -> String {
    if r.backlinks.is_empty() {
        return format!("No notes link to `{}`.", r.target);
    }
    let mut out = format!(
        "Notes linking to `{}` ({}):\n\n",
        r.target,
        r.backlinks.len()
    );
    for b in &r.backlinks {
        out.push_str(&format!("- `{}` via [[{}]]\n", b.source_note, b.wikilink));
    }
    out
}

/// `doctrack cache status`
pub fn cache_status(root: &Path) -> Result<CacheStatusReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(CacheStatusReport {
            vault_exists: false,
            status: None,
        });
    }
    Ok(CacheStatusReport {
        vault_exists: true,
        status: Some(dt_index::cache::SymbolCache::inspect(root, &vault_root)),
    })
}

/// `doctrack cache clear`
pub fn cache_clear(root: &Path) -> Result<CacheClearReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(CacheClearReport {
            vault_exists: false,
            result: None,
        });
    }
    let result =
        dt_index::cache::SymbolCache::clear(&vault_root).context("clearing .doctrack/.cache/")?;
    Ok(CacheClearReport {
        vault_exists: true,
        result: Some(result),
    })
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn format_cache_status(r: &CacheStatusReport) -> String {
    let Some(s) = &r.status else {
        return "No .doctrack/ vault found in this directory.".to_string();
    };
    if !s.exists {
        return format!(
            "Symbol cache: not yet created ({}).\nRun `doctrack coverage` or `doctrack refresh` to populate it.",
            s.path
        );
    }
    if !s.valid {
        let reason = s.invalid_reason.as_deref().unwrap_or("invalid");
        return format!(
            "Symbol cache ({}) — invalid ({reason}), {}\nWill rebuild cleanly on the next indexed command.",
            s.path,
            format_bytes(s.size_bytes)
        );
    }
    let schema = s.schema_version.unwrap_or(0);
    let ver = s.cached_doctrack_version.as_deref().unwrap_or("unknown");
    format!(
        "Symbol cache: {} (v{}, schema {schema}, {})\n  Files: {} cached ({} fresh, {} stale)\n  Symbols: {}",
        s.path,
        ver,
        format_bytes(s.size_bytes),
        s.cached_files,
        s.fresh_files,
        s.stale_files,
        s.cached_symbols,
    )
}

pub fn format_cache_clear(r: &CacheClearReport) -> String {
    let Some(res) = &r.result else {
        return "No .doctrack/ vault found in this directory.".to_string();
    };
    if res.removed {
        format!(
            "Cleared symbol cache at {} (freed {}).",
            res.path,
            format_bytes(res.bytes_freed)
        )
    } else {
        format!("No symbol cache present at {}.", res.path)
    }
}
