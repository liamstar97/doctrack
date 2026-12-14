//! `doctrack reconcile`: the quality pass for older vaults.
//!
//! `plan` checks every note against the note rules and the code, and writes a
//! plan of batches to `.cache/reconcile-plan.json` in the vault. `apply
//! --mechanical` makes the fixes that need no judgment. `signal` is the cheap
//! check that `refresh` also runs to say when a pass is worth it. The agent
//! batches (`next` and `done`) live in `reconcile_pass`.
//!
//! A pass is opt-in. No hook or CI job runs `plan` or `apply`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use dt_index::validate::IssueKind;
use dt_index::vault_location;
use serde::{Deserialize, Serialize};

use crate::migrate::{self, MigrateOptions, MigrateScope};

/// Where the plan is kept, inside the vault.
pub const PLAN_FILE: &str = ".cache/reconcile-plan.json";
/// The vault's record of the rules it was last checked against.
pub const CONFIG_FILE: &str = "doctrack.toml";

/// The share of notes failing current checks above which a pass is recommended.
pub const FAILING_PCT: u32 = 20;
/// The share of notes whose code moved on above which a pass is recommended.
pub const MOVED_PCT: u32 = 15;
/// A note's code moved on when its covered files changed by more than this
/// share of their lines since the note was last edited.
pub const MOVED_LINES_PCT: u32 = 30;
/// The most notes in one agent batch.
pub const BATCH_NOTES: usize = 10;
/// The most undocumented files in one new-notes batch.
pub const BATCH_NEW_FILES: usize = 10;

/// Who fixes a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fix {
    /// `doctrack reconcile apply --mechanical` fixes it.
    Mechanical,
    /// An agent fixes it against the code.
    Judgment,
}

/// What kind of agent work a judgment rule needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    /// Reshape the note: trim, split, add a box. No code reading.
    Shape,
    /// Check the note's claims against the code.
    Code,
    /// Write notes for files that have none.
    New,
}

/// One note rule and the doctrack version that added it.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Rule {
    pub id: &'static str,
    pub added: &'static str,
    pub fix: Fix,
    pub work: Work,
    /// True when the rule changes what a good note looks like, so a vault
    /// checked before it was added may need a pass.
    pub changes_shape: bool,
    pub title: &'static str,
}

/// Every rule the pass checks. Rules added by this unreleased work are marked
/// 4.3.0, the version it is expected to ship in.
pub const RULES: &[Rule] = &[
    Rule {
        id: "stale-file-ref",
        added: "4.0.0",
        fix: Fix::Judgment,
        work: Work::Code,
        changes_shape: false,
        title: "A file reference names no file",
    },
    Rule {
        id: "broken-link",
        added: "4.0.0",
        fix: Fix::Judgment,
        work: Work::Shape,
        changes_shape: false,
        title: "A wikilink names no note, and no single note fits",
    },
    Rule {
        id: "link-properties",
        added: "4.1.0",
        fix: Fix::Mechanical,
        work: Work::Shape,
        changes_shape: true,
        title: "Link properties, aliases and summary in the current form",
    },
    Rule {
        id: "doctrack-version",
        added: "4.1.0",
        fix: Fix::Mechanical,
        work: Work::Shape,
        changes_shape: false,
        title: "doctrack_version is the current schema",
    },
    Rule {
        id: "summary-missing",
        added: "4.1.0",
        fix: Fix::Judgment,
        work: Work::Shape,
        changes_shape: true,
        title: "The note has a summary",
    },
    Rule {
        id: "summary-length",
        added: "4.1.2",
        fix: Fix::Judgment,
        work: Work::Shape,
        changes_shape: true,
        title: "The summary is 40 words or fewer",
    },
    Rule {
        id: "table-link-pipe",
        added: "4.2.0",
        fix: Fix::Mechanical,
        work: Work::Shape,
        changes_shape: true,
        title: "Wikilinks in tables escape their alias pipe",
    },
    Rule {
        id: "audience-machine",
        added: "4.2.0",
        fix: Fix::Mechanical,
        work: Work::Shape,
        changes_shape: false,
        title: "doctrack/audience/machine is retired",
    },
    Rule {
        id: "generated-hash",
        added: "4.2.0",
        fix: Fix::Mechanical,
        work: Work::Shape,
        changes_shape: false,
        title: "Generated notes carry generated_hash",
    },
    Rule {
        id: "at-a-glance",
        added: "4.2.0",
        fix: Fix::Judgment,
        work: Work::Shape,
        changes_shape: true,
        title: "The note opens with an At a glance box",
    },
    Rule {
        id: "bullet-length",
        added: "4.2.0",
        fix: Fix::Judgment,
        work: Work::Shape,
        changes_shape: true,
        title: "Bullets are 60 words or fewer",
    },
    Rule {
        id: "list-length",
        added: "4.2.0",
        fix: Fix::Judgment,
        work: Work::Shape,
        changes_shape: true,
        title: "Lists have 15 items or fewer",
    },
    Rule {
        id: "broken-link-one-target",
        added: "4.3.0",
        fix: Fix::Mechanical,
        work: Work::Shape,
        changes_shape: false,
        title: "A broken wikilink with one note that fits is pointed at it",
    },
    Rule {
        id: "duplicate-note",
        added: "4.3.0",
        fix: Fix::Judgment,
        work: Work::Code,
        changes_shape: false,
        title: "Two notes don't cover exactly the same files",
    },
    Rule {
        id: "code-moved",
        added: "4.3.0",
        fix: Fix::Judgment,
        work: Work::Code,
        changes_shape: false,
        title: "The note's files changed by more than 30% of their lines since it was edited",
    },
];

/// Shape checks that count toward "notes failing current checks".
const SHAPE_CHECKS: &[&str] = &[
    "summary-missing",
    "summary-length",
    "at-a-glance",
    "bullet-length",
    "list-length",
    "table-link-pipe",
];

/// Note types that should open with an At a glance box.
const GLANCE_TYPES: &[&str] = &[
    "feature",
    "component",
    "concept",
    "decision",
    "interface",
    "guide",
];

/// The newest rule version: what a vault checked against every rule is at.
pub fn rules_version() -> &'static str {
    RULES
        .iter()
        .map(|r| r.added)
        .max_by_key(|v| version_key(v))
        .unwrap_or("4.0.0")
}

pub fn rule(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id)
}

fn version_key(v: &str) -> (u32, u32, u32) {
    let mut it = v
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse::<u32>().unwrap_or(0));
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

fn newer(rule: &Rule, since: Option<&str>) -> bool {
    since.is_none_or(|s| version_key(rule.added) > version_key(s))
}

// ---------------------------------------------------------------------------
// doctrack.toml
// ---------------------------------------------------------------------------

/// `doctrack.toml` in the vault: which rules the vault was last checked
/// against, and when the last pass finished. No change log is kept here; the
/// details of a pass go in its pull request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VaultConfig {
    pub rules_version: Option<String>,
    pub last_pass_date: Option<String>,
    pub last_pass_commit: Option<String>,
}

impl VaultConfig {
    pub fn read(vault: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(vault.join(CONFIG_FILE)).ok()?;
        Some(Self::parse(&raw))
    }

    /// Read the `[reconcile]` table. Only `key = "value"` lines are understood,
    /// which is all doctrack writes.
    pub fn parse(raw: &str) -> Self {
        let mut cfg = Self::default();
        let mut table = String::new();
        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with('#') || t.is_empty() {
                continue;
            }
            if t.starts_with('[') {
                table = t.trim_matches(|c| c == '[' || c == ']').trim().to_string();
                continue;
            }
            if table != "reconcile" {
                continue;
            }
            let Some((k, v)) = t.split_once('=') else {
                continue;
            };
            let v = v.trim();
            let v = v.split(" #").next().unwrap_or(v).trim();
            let v = v.trim_matches('"').to_string();
            match k.trim() {
                "rules_version" => cfg.rules_version = Some(v),
                "last_pass_date" => cfg.last_pass_date = Some(v),
                "last_pass_commit" => cfg.last_pass_commit = Some(v),
                _ => {}
            }
        }
        cfg
    }

    pub fn render(&self) -> String {
        let mut out = String::from(
            "# Written by doctrack. Records which note rules this vault was last\n# checked against. `doctrack reconcile` reads it.\n\n[reconcile]\n",
        );
        if let Some(v) = &self.rules_version {
            out.push_str(&format!("rules_version = \"{v}\"\n"));
        }
        if let Some(v) = &self.last_pass_date {
            out.push_str(&format!("last_pass_date = \"{v}\"\n"));
        }
        if let Some(v) = &self.last_pass_commit {
            out.push_str(&format!("last_pass_commit = \"{v}\"\n"));
        }
        out
    }

    pub fn write(&self, vault: &Path) -> Result<()> {
        std::fs::write(vault.join(CONFIG_FILE), self.render())
            .with_context(|| format!("writing {CONFIG_FILE}"))
    }

    /// A new vault is written to the current rules.
    pub fn for_new_vault() -> Self {
        Self {
            rules_version: Some(rules_version().to_string()),
            ..Self::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Findings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub rule: String,
    pub fix: Fix,
    pub detail: String,
}

/// One note and what the checks found in it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteFindings {
    /// Vault-relative path, e.g. `components/auth/login.md`.
    pub path: String,
    /// The feature the note belongs to, used to group batches.
    pub feature: String,
    pub findings: Vec<Finding>,
    /// Covered code files that exist.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(skip)]
    pub bytes: usize,
}

impl NoteFindings {
    fn judgment(&self) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(|f| f.fix == Fix::Judgment)
    }
}

/// Everything the checks found, for every rule, before any scope is applied.
pub(crate) struct Scan {
    pub(crate) notes: Vec<NoteFindings>,
    pub(crate) undocumented: Vec<String>,
    pub(crate) total_notes: usize,
    /// Code files the coverage check counts.
    pub(crate) code_files: usize,
    /// The oldest `doctrack_version` in the vault.
    pub(crate) oldest_version: Option<String>,
}

fn rel_string(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn add(list: &mut Vec<Finding>, rule: &str, detail: impl Into<String>) {
    let fix = self::rule(rule).map(|r| r.fix).unwrap_or(Fix::Judgment);
    list.push(Finding {
        rule: rule.to_string(),
        fix,
        detail: detail.into(),
    });
}

pub(crate) fn scan(root: &Path) -> Result<Scan> {
    let vault = vault_location::vault_root(root);
    let index = dt_index::index::Index::new(root.to_path_buf(), vault.clone());
    index.build_vault_only()?;

    let validation = crate::commands::validate(root, None)?;
    let mut issues: HashMap<String, Vec<(IssueKind, String)>> = HashMap::new();
    for r in validation.results {
        issues
            .entry(r.note.replace('\\', "/"))
            .or_default()
            .extend(r.issues.into_iter().map(|i| (i.kind, i.message)));
    }

    let mut upgrades: HashMap<String, crate::properties::NoteUpgrade> = HashMap::new();
    for (rel, change) in crate::properties::planned_upgrades(&vault) {
        upgrades.insert(rel_string(&rel), change);
    }

    let fixable = broken_link_fixes(&index);
    let moved = code_moved(root, &vault, &index);

    let mut notes = Vec::new();
    let mut oldest: Option<String> = None;
    let mut entries: Vec<_> = index
        .vault_notes
        .iter()
        .map(|e| (e.key().clone(), e.value().clone()))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let total_notes = entries.len();
    for (path, note) in entries {
        let rel = rel_string(path.strip_prefix(&vault).unwrap_or(&path));
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        let version = frontmatter_value(&raw, "doctrack_version");
        if let Some(v) = &version
            && oldest
                .as_ref()
                .is_none_or(|o| version_key(v) < version_key(o))
        {
            oldest = Some(v.clone());
        }
        let mut f = Vec::new();

        if let Some(up) = upgrades.get(&rel) {
            if up.table_links_escaped > 0 {
                add(
                    &mut f,
                    "table-link-pipe",
                    format!("{} table link(s) to escape", up.table_links_escaped),
                );
            }
            if up.machine_retagged {
                add(
                    &mut f,
                    "audience-machine",
                    "tagged doctrack/audience/machine",
                );
            }
            if up.generated_hash_written {
                add(
                    &mut f,
                    "generated-hash",
                    "generated_hash missing or out of date",
                );
            }
            let props = crate::properties::NoteUpgrade {
                table_links_escaped: 0,
                machine_retagged: false,
                generated_hash_written: false,
                ..up.clone()
            };
            if !props.is_empty() {
                add(
                    &mut f,
                    "link-properties",
                    "properties not in the current form",
                );
            }
        }
        if version
            .as_deref()
            .is_some_and(|v| version_key(v) < version_key(migrate::TARGET_VERSION))
        {
            add(
                &mut f,
                "doctrack-version",
                format!(
                    "doctrack_version {} is not {}",
                    version.as_deref().unwrap_or(""),
                    migrate::TARGET_VERSION
                ),
            );
        }
        for (target, to) in fixable.get(&path).into_iter().flatten() {
            add(
                &mut f,
                "broken-link-one-target",
                format!("[[{target}]] can point at [[{to}]]"),
            );
        }

        let generated = note.frontmatter.generated;
        let mut stale = 0usize;
        for (kind, msg) in issues.get(&rel).into_iter().flatten() {
            match kind {
                IssueKind::LongSummary if !generated => add(&mut f, "summary-length", msg),
                IssueKind::LongBullet if !generated => add(&mut f, "bullet-length", msg),
                IssueKind::LongList if !generated => add(&mut f, "list-length", msg),
                IssueKind::DuplicateNote => add(&mut f, "duplicate-note", msg),
                IssueKind::StaleFileRef => stale += 1,
                IssueKind::BrokenWikilink => {
                    let fixed = fixable
                        .get(&path)
                        .is_some_and(|l| l.iter().any(|(t, _)| msg.contains(&format!("[[{t}]]"))));
                    if !fixed {
                        add(&mut f, "broken-link", msg);
                    }
                }
                _ => {}
            }
        }
        if stale > 0 {
            add(
                &mut f,
                "stale-file-ref",
                format!("{stale} file reference(s) name no file"),
            );
        }
        if !generated {
            let summary = note.frontmatter.summary.as_deref().unwrap_or("").trim();
            let would_draft = upgrades.get(&rel).is_some_and(|u| u.summary_added);
            if summary.is_empty() && !would_draft {
                add(&mut f, "summary-missing", "no summary property");
            }
            let ty = note
                .frontmatter
                .note_type
                .as_deref()
                .unwrap_or(&note.note_type);
            if GLANCE_TYPES.contains(&ty) && !has_glance(&note.body) {
                add(&mut f, "at-a-glance", "no At a glance box");
            }
            if let Some(pct) = moved.get(&path) {
                add(
                    &mut f,
                    "code-moved",
                    format!(
                        "covered files changed by {pct}% of their lines since the note was edited"
                    ),
                );
            }
        }

        let files: Vec<String> = note
            .frontmatter
            .files
            .iter()
            .filter(|p| root.join(p).is_file())
            .cloned()
            .collect();
        notes.push(NoteFindings {
            feature: feature_of(&rel, &note),
            path: rel,
            findings: f,
            files,
            bytes: raw.len(),
        });
    }

    let coverage = crate::commands::coverage(root)?;
    let mut undocumented = coverage.undocumented_files;
    undocumented.sort();
    Ok(Scan {
        notes,
        undocumented,
        total_notes,
        code_files: coverage.code_files,
        oldest_version: oldest,
    })
}

pub(crate) fn has_glance(body: &str) -> bool {
    body.lines().any(|l| {
        let t = l.trim_start().trim_start_matches('>').trim_start();
        t.to_ascii_lowercase().starts_with("[!abstract]")
    })
}

/// A top-level `key: value` from the frontmatter, unquoted.
fn frontmatter_value(raw: &str, key: &str) -> Option<String> {
    let rest = raw.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    rest[..end].lines().find_map(|l| {
        let v = l.strip_prefix(key)?.strip_prefix(':')?;
        Some(v.trim().trim_matches('"').trim_matches('\'').to_string())
    })
}

/// The feature a note belongs to: its `feature` property, itself when it is a
/// feature note, or else its folder.
fn feature_of(rel: &str, note: &dt_index::vault::VaultNote) -> String {
    if let Some((_, t)) = note.property_links.iter().find(|(k, _)| k == "feature") {
        return dt_index::vault::normalize_wikilink_target(t).to_string();
    }
    let stem = rel.strip_suffix(".md").unwrap_or(rel);
    let ty = note
        .frontmatter
        .note_type
        .as_deref()
        .unwrap_or(&note.note_type);
    if ty == "feature" {
        return stem.to_string();
    }
    match stem.rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => "(vault root)".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Broken links with one target
// ---------------------------------------------------------------------------

fn link_key(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c == ' ' || c == '_' { '-' } else { c })
        .collect()
}

/// For each note, its broken wikilinks that one note's file name fits, as
/// `(target, vault-relative path of that note without .md)`.
fn broken_link_fixes(index: &dt_index::index::Index) -> HashMap<PathBuf, Vec<(String, String)>> {
    let vault = &index.vault_root;
    let mut by_stem: HashMap<String, Vec<String>> = HashMap::new();
    for e in index.vault_notes.iter() {
        let rel = rel_string(e.key().strip_prefix(vault).unwrap_or(e.key()));
        let rel = rel.strip_suffix(".md").unwrap_or(&rel).to_string();
        let stem = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        by_stem.entry(link_key(&stem)).or_default().push(rel);
    }
    let mut out: HashMap<PathBuf, Vec<(String, String)>> = HashMap::new();
    for e in index.vault_notes.iter() {
        let mut seen = BTreeSet::new();
        for link in &e.value().wikilinks {
            if !seen.insert(link.clone()) {
                continue;
            }
            if !matches!(
                index.resolve_wikilink(link),
                dt_index::index::WikilinkResolution::Broken
            ) {
                continue;
            }
            if Path::new(link).extension().is_some() {
                continue;
            }
            let last = link.rsplit('/').next().unwrap_or(link);
            if let Some(c) = by_stem.get(&link_key(last))
                && c.len() == 1
            {
                out.entry(e.key().clone())
                    .or_default()
                    .push((link.clone(), c[0].clone()));
            }
        }
    }
    for v in out.values_mut() {
        v.sort();
    }
    out
}

/// Rewrite each `[[target...]]` span whose target is a key of `fixes`,
/// outside fenced code. Keeps any `#anchor` and alias. Returns the new text
/// and how many links changed.
pub fn rewrite_links(content: &str, fixes: &BTreeMap<String, String>) -> (String, usize) {
    let mut out = String::with_capacity(content.len());
    let mut changed = 0;
    let mut fence = false;
    for line in content.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            out.push_str(line);
            continue;
        }
        if fence || !line.contains("[[") {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find("[[") {
            out.push_str(&rest[..start + 2]);
            rest = &rest[start + 2..];
            let Some(end) = rest.find("]]") else {
                break;
            };
            let inner = &rest[..end];
            let target = dt_index::vault::normalize_wikilink_target(inner);
            match fixes.get(target) {
                Some(to) => {
                    let cut = inner
                        .find(['#', '|'])
                        .map(|i| if inner[..i].ends_with('\\') { i - 1 } else { i })
                        .unwrap_or(inner.len());
                    out.push_str(to);
                    out.push_str(&inner[cut..]);
                    changed += 1;
                }
                None => out.push_str(inner),
            }
            out.push_str("]]");
            rest = &rest[end + 2..];
        }
        out.push_str(rest);
    }
    (out, changed)
}

// ---------------------------------------------------------------------------
// Code moved on
// ---------------------------------------------------------------------------

pub(crate) fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Notes whose covered files changed by more than `MOVED_LINES_PCT` of their
/// lines since the note was last edited, with the percentage.
fn code_moved(root: &Path, vault: &Path, index: &dt_index::index::Index) -> HashMap<PathBuf, u32> {
    let mut out = HashMap::new();
    if git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_none() {
        return out;
    }
    // The last commit that touched each note, newest first, in one log.
    let mut last_commit: HashMap<PathBuf, String> = HashMap::new();
    if let Ok(rel_vault) = vault.strip_prefix(root) {
        let rel = rel_string(rel_vault);
        if let Some(log) = git(root, &["log", "--format=%x00%H", "--name-only", "--", &rel]) {
            let mut commit = String::new();
            for line in log.lines() {
                if let Some(h) = line.strip_prefix('\0') {
                    commit = h.trim().to_string();
                } else if !line.trim().is_empty() {
                    last_commit
                        .entry(root.join(line.trim()))
                        .or_insert_with(|| commit.clone());
                }
            }
        }
    }
    let mut by_commit: BTreeMap<String, Vec<(PathBuf, Vec<String>)>> = BTreeMap::new();
    for e in index.vault_notes.iter() {
        if e.value().frontmatter.generated {
            continue;
        }
        let files: Vec<String> = e
            .value()
            .frontmatter
            .files
            .iter()
            .filter(|f| root.join(f).is_file())
            .cloned()
            .collect();
        if files.is_empty() {
            continue;
        }
        let commit = match last_commit.get(e.key()) {
            Some(c) => c.clone(),
            None => {
                // A note git doesn't track (a personal vault, or not committed
                // yet): use the newest commit before its modified time.
                let Some(secs) = std::fs::metadata(e.key())
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                else {
                    continue;
                };
                let before = format!("--before=@{secs}");
                match git(root, &["rev-list", "-1", &before, "HEAD"]) {
                    Some(c) if !c.trim().is_empty() => c.trim().to_string(),
                    _ => continue,
                }
            }
        };
        by_commit
            .entry(commit)
            .or_default()
            .push((e.key().clone(), files));
    }
    for (commit, notes) in by_commit {
        let all: BTreeSet<&String> = notes.iter().flat_map(|(_, f)| f).collect();
        let mut args = vec!["diff", "--numstat", commit.as_str(), "--"];
        args.extend(all.iter().map(|s| s.as_str()));
        let Some(stat) = git(root, &args) else {
            continue;
        };
        let mut changed: HashMap<String, usize> = HashMap::new();
        for line in stat.lines() {
            let mut parts = line.split('\t');
            let (Some(a), Some(d), Some(p)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let n = a.parse::<usize>().unwrap_or(0) + d.parse::<usize>().unwrap_or(0);
            changed.insert(p.to_string(), n);
        }
        for (note, files) in notes {
            let mut lines = 0usize;
            let mut delta = 0usize;
            for f in &files {
                lines += std::fs::read_to_string(root.join(f))
                    .map(|s| s.lines().count())
                    .unwrap_or(0);
                delta += changed.get(f).copied().unwrap_or(0);
            }
            let pct = (delta * 100 / lines.max(1)) as u32;
            if pct > MOVED_LINES_PCT {
                out.insert(note, pct);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Plan
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct PlanOptions {
    /// Check every rule, not only those added since the last pass.
    pub full: bool,
    /// Only notes and files under these vault folders or code paths.
    pub paths: Vec<String>,
    /// Drop the progress of an unfinished pass and plan from scratch.
    pub restart: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Batch {
    pub id: String,
    pub feature: String,
    pub work: Work,
    pub notes: Vec<String>,
    /// Code files the batch covers; for a new-notes batch, the files to document.
    pub files: Vec<String>,
    pub findings: usize,
    pub tokens: usize,
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Estimate {
    pub notes: usize,
    pub new_files: usize,
    pub batches: usize,
    pub tokens: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub schema: u32,
    pub commit: Option<String>,
    pub date: String,
    /// Rules newer than this version are checked; `None` means every rule.
    pub rules_since: Option<String>,
    /// True when the plan checks every rule (`--full`).
    #[serde(default)]
    pub full: bool,
    pub rules: Vec<String>,
    pub paths: Vec<String>,
    /// The vault's quality score when the plan was made.
    #[serde(default)]
    pub score: Option<f64>,
    /// Notes with a mechanical finding: run `reconcile apply --mechanical`.
    pub mechanical_notes: usize,
    pub estimate: Estimate,
    pub batches: Vec<Batch>,
    pub notes: Vec<NoteFindings>,
}

fn in_scope(paths: &[String], note: &NoteFindings) -> bool {
    paths.is_empty()
        || paths.iter().any(|p| {
            let p = p.trim_end_matches('/');
            note.path.starts_with(p)
                || note.feature.starts_with(p)
                || note.files.iter().any(|f| f.starts_with(p))
        })
}

/// Default scope: rules since `rules_version` in doctrack.toml, or since the
/// oldest `doctrack_version` in the vault when the file doesn't exist yet.
fn rules_since(vault: &Path, oldest: Option<&str>) -> Option<String> {
    VaultConfig::read(vault)
        .and_then(|c| c.rules_version)
        .or_else(|| oldest.map(str::to_string))
}

/// New-notes batches group files by their first two folders, such as
/// `packages/ide`, so one batch documents one area of the code.
fn new_file_group(file: &str) -> String {
    let dirs: Vec<&str> = file.split('/').collect();
    match dirs.len() {
        0 | 1 => ".".to_string(),
        2 => dirs[0].to_string(),
        _ => format!("{}/{}", dirs[0], dirs[1]),
    }
}

const BATCH_OVERHEAD_TOKENS: usize = 1500;
const NEW_FILE_TOKENS: usize = 600;

fn build_plan(root: &Path, scan: Scan, opts: &PlanOptions, frozen: &[Batch]) -> Plan {
    let vault = vault_location::vault_root(root);
    let since = if opts.full {
        None
    } else {
        rules_since(&vault, scan.oldest_version.as_deref())
    };
    let active: Vec<&Rule> = RULES
        .iter()
        .filter(|r| newer(r, since.as_deref()))
        .collect();
    let active_ids: BTreeSet<&str> = active.iter().map(|r| r.id).collect();

    let mut notes: Vec<NoteFindings> = scan
        .notes
        .into_iter()
        .filter(|n| in_scope(&opts.paths, n))
        .map(|mut n| {
            n.findings.retain(|f| active_ids.contains(f.rule.as_str()));
            n
        })
        .filter(|n| !n.findings.is_empty())
        .collect();
    notes.sort_by(|a, b| a.path.cmp(&b.path));

    let mechanical_notes = notes
        .iter()
        .filter(|n| n.findings.iter().any(|f| f.fix == Fix::Mechanical))
        .count();

    // Notes and files that a started batch already holds stay in it.
    let held_notes: BTreeSet<&str> = frozen
        .iter()
        .flat_map(|b| b.notes.iter().map(String::as_str))
        .collect();
    let held_files: BTreeSet<&str> = frozen
        .iter()
        .filter(|b| b.work == Work::New)
        .flat_map(|b| b.files.iter().map(String::as_str))
        .collect();

    // Agent batches: notes with judgment findings, one feature per batch.
    let mut groups: BTreeMap<String, Vec<&NoteFindings>> = BTreeMap::new();
    for n in notes
        .iter()
        .filter(|n| n.judgment().next().is_some() && !held_notes.contains(n.path.as_str()))
    {
        groups.entry(n.feature.clone()).or_default().push(n);
    }
    let mut batches = Vec::new();
    for (feature, group) in groups {
        for chunk in group.chunks(BATCH_NOTES) {
            let code = chunk.iter().any(|n| {
                n.judgment()
                    .any(|f| rule(&f.rule).is_some_and(|r| r.work == Work::Code))
            });
            let files: BTreeSet<String> = if code {
                chunk.iter().flat_map(|n| n.files.iter().cloned()).collect()
            } else {
                BTreeSet::new()
            };
            let code_bytes: usize = files
                .iter()
                .map(|f| {
                    std::fs::metadata(root.join(f))
                        .map(|m| m.len() as usize)
                        .unwrap_or(0)
                })
                .sum();
            let note_bytes: usize = chunk.iter().map(|n| n.bytes).sum();
            batches.push(Batch {
                id: String::new(),
                feature: feature.clone(),
                work: if code { Work::Code } else { Work::Shape },
                notes: chunk.iter().map(|n| n.path.clone()).collect(),
                files: files.into_iter().collect(),
                findings: chunk.iter().map(|n| n.judgment().count()).sum(),
                tokens: BATCH_OVERHEAD_TOKENS + (note_bytes + code_bytes) / 4,
                status: "pending".to_string(),
            });
        }
    }
    // Worst first: most findings per batch, then by feature for a stable order.
    batches.sort_by(|a, b| {
        b.findings
            .cmp(&a.findings)
            .then_with(|| a.feature.cmp(&b.feature))
            .then_with(|| a.notes.cmp(&b.notes))
    });

    // New notes go last, in their own batches.
    let new_files: Vec<String> = scan
        .undocumented
        .into_iter()
        .filter(|f| {
            opts.paths.is_empty()
                || opts
                    .paths
                    .iter()
                    .any(|p| f.starts_with(p.trim_end_matches('/')))
        })
        .filter(|f| !held_files.contains(f.as_str()))
        .collect();
    let mut by_dir: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in &new_files {
        by_dir.entry(new_file_group(f)).or_default().push(f.clone());
    }
    for (dir, files) in by_dir {
        for chunk in files.chunks(BATCH_NEW_FILES) {
            let bytes: usize = chunk
                .iter()
                .map(|f| {
                    std::fs::metadata(root.join(f))
                        .map(|m| m.len() as usize)
                        .unwrap_or(0)
                })
                .sum();
            batches.push(Batch {
                id: String::new(),
                feature: dir.clone(),
                work: Work::New,
                notes: Vec::new(),
                files: chunk.to_vec(),
                findings: chunk.len(),
                tokens: BATCH_OVERHEAD_TOKENS + bytes / 4 + NEW_FILE_TOKENS * chunk.len(),
                status: "pending".to_string(),
            });
        }
    }
    // Started batches keep their ids and come first; new ones follow.
    let first = frozen
        .iter()
        .filter_map(|b| b.id.strip_prefix('b').and_then(|n| n.parse::<usize>().ok()))
        .max()
        .unwrap_or(0);
    for (i, b) in batches.iter_mut().enumerate() {
        b.id = format!("b{:02}", first + i + 1);
    }
    let mut all: Vec<Batch> = frozen.to_vec();
    all.extend(batches);
    let batches = all;

    let estimate = Estimate {
        notes: batches.iter().map(|b| b.notes.len()).sum(),
        new_files: batches
            .iter()
            .filter(|b| b.work == Work::New)
            .map(|b| b.files.len())
            .sum(),
        batches: batches.len(),
        tokens: batches.iter().map(|b| b.tokens).sum(),
    };
    Plan {
        schema: 1,
        commit: git(root, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string()),
        date: today(),
        rules_since: since,
        full: opts.full,
        rules: active.iter().map(|r| r.id.to_string()).collect(),
        paths: opts.paths.clone(),
        score: None,
        mechanical_notes,
        estimate,
        batches,
        notes,
    }
}

pub(crate) fn today() -> String {
    std::env::var("DOCTRACK_NOW")
        .ok()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(chrono::Utc::now)
        .format("%Y-%m-%d")
        .to_string()
}

/// `doctrack reconcile plan`: scan, build the plan and write it.
///
/// While a pass is unfinished, batches it already started or finished keep
/// their notes, ids and status, and only the rest is planned again, so an
/// interrupted pass picks up where it stopped. Once every batch is done, or
/// with `restart`, the next plan starts from scratch.
pub fn plan(root: &Path, opts: &PlanOptions) -> Result<Plan> {
    let vault = vault_location::vault_root(root);
    if !vault.exists() {
        anyhow::bail!("no vault found; run `doctrack init` first");
    }
    let scan = scan(root)?;
    let score = crate::reconcile_pass::quality_from_scan(&scan).score;
    let frozen: Vec<Batch> = match read_plan(&vault) {
        Some(old) if !opts.restart && old.batches.iter().any(|b| b.status != "done") => old
            .batches
            .into_iter()
            .filter(|b| b.status == "done" || b.status == "in_progress")
            .collect(),
        _ => Vec::new(),
    };
    let mut plan = build_plan(root, scan, opts, &frozen);
    plan.score = Some(score);
    write_plan(&vault, &plan)?;
    Ok(plan)
}

pub fn read_plan(vault: &Path) -> Option<Plan> {
    let raw = std::fs::read_to_string(vault.join(PLAN_FILE)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Write through a temp file and rename, so an interrupted write never leaves
/// half a plan behind.
pub(crate) fn write_plan(vault: &Path, plan: &Plan) -> Result<()> {
    let path = vault.join(PLAN_FILE);
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(plan)? + "\n")?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn format_plan(p: &Plan) -> String {
    let mut out = String::new();
    let scope = match &p.rules_since {
        Some(v) => format!("note rules added after {v}"),
        None => "every note rule".to_string(),
    };
    out.push_str(&format!(
        "Doctrack reconcile plan, checked against {scope}.\n"
    ));
    if p.batches.is_empty() && p.mechanical_notes == 0 {
        out.push_str("Nothing to do: no note in scope has a finding.\n");
        return out;
    }
    out.push_str(&format!(
        "About {} note(s) and {} new file(s) in {} batch(es), roughly {} tokens of agent work.\n",
        p.estimate.notes,
        p.estimate.new_files,
        p.estimate.batches,
        group_digits(p.estimate.tokens)
    ));
    if let Some(score) = p.score {
        out.push_str(&format!("Quality score now: {score:.1} out of 100.\n"));
    }
    if p.mechanical_notes > 0 {
        out.push_str(&format!(
            "{} note(s) have fixes that need no agent. Run `doctrack reconcile apply --mechanical` first.\n",
            p.mechanical_notes
        ));
    }
    if !p.batches.is_empty() {
        out.push_str("\nBatches, worst first:\n");
        for b in &p.batches {
            let what = match b.work {
                Work::Shape => format!("{} note(s), shape work", b.notes.len()),
                Work::Code => format!("{} note(s), code work", b.notes.len()),
                Work::New => format!("{} file(s) with no note", b.files.len()),
            };
            let status = if b.status == "pending" {
                String::new()
            } else {
                format!(" [{}]", b.status)
            };
            out.push_str(&format!(
                "  {} {}: {}, {} finding(s), ~{} tokens{}\n",
                b.id,
                b.feature,
                what,
                b.findings,
                group_digits(b.tokens),
                status
            ));
        }
    }
    out.push_str(&format!(
        "\nPlan written to {PLAN_FILE} in the vault. A pass is opt-in: nothing runs until someone asks for it. `doctrack reconcile next` hands out the first batch after a confirm.\n"
    ));
    out
}

fn group_digits(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---------------------------------------------------------------------------
// Mechanical fixes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize)]
pub struct ApplyReport {
    pub dry_run: bool,
    /// What the vault part of `migrate` did: properties, table links, tags,
    /// generated hashes and doctrack_version.
    pub migrate_actions: Vec<String>,
    pub links_repointed: usize,
    pub link_notes: usize,
    pub notes_before: usize,
    pub notes_after: usize,
    /// Notes that existed before and don't after. Always empty unless
    /// something went wrong; the eval and tests check it.
    pub notes_removed: Vec<String>,
}

/// `doctrack reconcile apply --mechanical`: the vault part of `migrate`, then
/// point each broken link that one note fits at that note. Running it twice
/// changes nothing the second time.
pub fn apply_mechanical(root: &Path, dry_run: bool) -> Result<ApplyReport> {
    let vault = vault_location::vault_root(root);
    if !vault.exists() {
        anyhow::bail!("no vault found; run `doctrack init` first");
    }
    let notes = |v: &Path| -> BTreeSet<String> {
        walkdir::WalkDir::new(v)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let rel = e.path().strip_prefix(v).ok()?;
                (e.path().extension().is_some_and(|x| x == "md")
                    && !dt_index::vault::is_vault_internal(rel))
                .then(|| rel_string(rel))
            })
            .collect()
    };
    let before = notes(&vault);
    let mut report = ApplyReport {
        dry_run,
        notes_before: before.len(),
        ..ApplyReport::default()
    };
    let m = migrate::migrate(
        root,
        MigrateOptions {
            dry_run,
            no_claude_shim: true,
            scope: MigrateScope::VaultOnly,
        },
    )?;
    report.migrate_actions = m.actions;

    let index = dt_index::index::Index::new(root.to_path_buf(), vault.clone());
    index.build_vault_only()?;
    for (path, fixes) in broken_link_fixes(&index) {
        let map: BTreeMap<String, String> = fixes.into_iter().collect();
        let raw = std::fs::read_to_string(&path)?;
        let (new, n) = rewrite_links(&raw, &map);
        if n > 0 {
            report.links_repointed += n;
            report.link_notes += 1;
            if !dry_run {
                std::fs::write(&path, new)?;
            }
        }
    }
    let after = notes(&vault);
    report.notes_after = after.len();
    report.notes_removed = before.difference(&after).cloned().collect();
    Ok(report)
}

pub fn format_apply(r: &ApplyReport) -> String {
    let verb = if r.dry_run { "Would make" } else { "Made" };
    let mut out = String::new();
    if r.migrate_actions.is_empty() && r.links_repointed == 0 {
        return "Doctrack: no mechanical fixes needed.\n".to_string();
    }
    out.push_str(&format!("Doctrack: {verb} the mechanical fixes.\n"));
    for a in &r.migrate_actions {
        out.push_str(&format!("  - {a}\n"));
    }
    if r.links_repointed > 0 {
        out.push_str(&format!(
            "  - Pointed {} broken link(s) in {} note(s) at the one note each fits.\n",
            r.links_repointed, r.link_notes
        ));
    }
    out.push_str(&format!(
        "Notes before: {}, after: {}.\n",
        r.notes_before, r.notes_after
    ));
    for n in &r.notes_removed {
        out.push_str(&format!("  ! {n} is gone\n"));
    }
    out
}

// ---------------------------------------------------------------------------
// Signal
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct LastPass {
    pub date: Option<String>,
    pub commit: Option<String>,
    pub commits_since: Option<usize>,
    pub days_since: Option<i64>,
}

/// The cheap check behind "a reconcile pass is recommended". It uses the
/// index, validate and git, and no agent.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Signal {
    pub notes: usize,
    /// Where the rules version came from: `doctrack.toml`, the oldest
    /// `doctrack_version` in the vault, or nowhere.
    pub rules_since: Option<String>,
    pub rules_source: String,
    /// Rules that change note shape, added since `rules_since`.
    pub new_rules: Vec<String>,
    pub failing: usize,
    pub failing_pct: u32,
    pub moved: usize,
    pub moved_pct: u32,
    pub last_pass: Option<LastPass>,
    pub recommended: bool,
    pub reasons: Vec<String>,
    pub estimate: Estimate,
}

pub fn signal(root: &Path) -> Result<Signal> {
    let vault = vault_location::vault_root(root);
    if !vault.exists() {
        return Ok(Signal::default());
    }
    let scan = scan(root)?;
    let cfg = VaultConfig::read(&vault);
    let (since, source) = match cfg.as_ref().and_then(|c| c.rules_version.clone()) {
        Some(v) => (Some(v), CONFIG_FILE.to_string()),
        None => match &scan.oldest_version {
            Some(v) => (Some(v.clone()), "oldest doctrack_version".to_string()),
            None => (None, "none".to_string()),
        },
    };
    let new_rules: Vec<String> = RULES
        .iter()
        .filter(|r| r.changes_shape && newer(r, since.as_deref()))
        .map(|r| r.id.to_string())
        .collect();
    let total = scan.total_notes;
    let failing = scan
        .notes
        .iter()
        .filter(|n| {
            n.findings
                .iter()
                .any(|f| SHAPE_CHECKS.contains(&f.rule.as_str()))
        })
        .count();
    let moved = scan
        .notes
        .iter()
        .filter(|n| n.findings.iter().any(|f| f.rule == "code-moved"))
        .count();
    let pct = |n: usize| (n * 100 / total.max(1)) as u32;
    let mut s = Signal {
        notes: total,
        rules_since: since,
        rules_source: source,
        new_rules,
        failing,
        failing_pct: pct(failing),
        moved,
        moved_pct: pct(moved),
        ..Signal::default()
    };
    if let Some(c) = &cfg
        && (c.last_pass_date.is_some() || c.last_pass_commit.is_some())
    {
        let commits_since = c.last_pass_commit.as_ref().and_then(|h| {
            git(root, &["rev-list", "--count", &format!("{h}..HEAD")])
                .and_then(|s| s.trim().parse().ok())
        });
        let days_since = c.last_pass_date.as_ref().and_then(|d| {
            let d = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
            let now = chrono::NaiveDate::parse_from_str(&today(), "%Y-%m-%d").ok()?;
            Some((now - d).num_days())
        });
        s.last_pass = Some(LastPass {
            date: c.last_pass_date.clone(),
            commit: c.last_pass_commit.clone(),
            commits_since,
            days_since,
        });
    }
    if s.failing_pct > FAILING_PCT {
        s.reasons
            .push(format!("{}% of notes fail current checks", s.failing_pct));
    }
    if !s.new_rules.is_empty() {
        s.reasons.push(format!(
            "{} note rule(s) are new since the vault was last checked",
            s.new_rules.len()
        ));
    }
    if s.moved_pct > MOVED_PCT {
        s.reasons.push(format!(
            "the code behind {}% of notes moved on since they were edited",
            s.moved_pct
        ));
    }
    s.recommended = !s.reasons.is_empty();
    if s.recommended {
        let plan = build_plan(root, scan, &PlanOptions::default(), &[]);
        s.estimate = plan.estimate;
    }
    Ok(s)
}

/// The one line `refresh` adds, or nothing when no pass is recommended.
pub fn signal_line(s: &Signal) -> Option<String> {
    if !s.recommended {
        return None;
    }
    let reasons = match s.reasons.as_slice() {
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
        [] => return None,
    };
    let scope = if s.estimate.new_files > 0 {
        format!(
            "{} notes and {} undocumented files",
            s.estimate.notes, s.estimate.new_files
        )
    } else {
        format!("{} notes", s.estimate.notes)
    };
    Some(format!(
        "A reconcile pass is recommended: {reasons}. About {scope} in {} batches. Run `doctrack reconcile plan` to see it; nothing runs until you ask.",
        s.estimate.batches
    ))
}

pub fn format_signal(s: &Signal) -> String {
    let mut out = format!(
        "Doctrack reconcile signal for {} note(s):\n  - Notes failing current checks: {} ({}%, recommends a pass over {FAILING_PCT}%)\n  - Notes whose code moved on: {} ({}%, recommends a pass over {MOVED_PCT}%)\n",
        s.notes, s.failing, s.failing_pct, s.moved, s.moved_pct
    );
    match &s.rules_since {
        Some(v) => out.push_str(&format!(
            "  - Note rules new since {v} (from {}): {}\n",
            s.rules_source,
            if s.new_rules.is_empty() {
                "none".to_string()
            } else {
                s.new_rules.join(", ")
            }
        )),
        None => out.push_str("  - No rules version recorded\n"),
    }
    if let Some(lp) = &s.last_pass {
        out.push_str(&format!(
            "  - Last pass: {}{}{}\n",
            lp.date.as_deref().unwrap_or("unknown date"),
            lp.commits_since
                .map(|n| format!(", {n} commit(s) ago"))
                .unwrap_or_default(),
            lp.days_since
                .map(|n| format!(", {n} day(s) ago"))
                .unwrap_or_default()
        ));
    }
    match signal_line(s) {
        Some(l) => out.push_str(&format!("{l}\n")),
        None => out.push_str("No reconcile pass is recommended.\n"),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips() {
        let c = VaultConfig {
            rules_version: Some("4.3.0".into()),
            last_pass_date: Some("2026-12-14".into()),
            last_pass_commit: Some("abc123".into()),
        };
        assert_eq!(VaultConfig::parse(&c.render()), c);
        assert_eq!(
            VaultConfig::parse("[other]\nrules_version = \"1\"\n"),
            VaultConfig::default()
        );
    }

    #[test]
    fn rules_version_is_the_newest_rule() {
        assert_eq!(rules_version(), "4.3.0");
        assert!(
            RULES
                .iter()
                .all(|r| version_key(r.added) <= version_key(rules_version()))
        );
        let ids: BTreeSet<_> = RULES.iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), RULES.len(), "rule ids are unique");
        for id in SHAPE_CHECKS {
            assert!(rule(id).is_some(), "{id}");
        }
    }

    #[test]
    fn rewrite_keeps_alias_anchor_and_table_escape() {
        let mut fixes = BTreeMap::new();
        fixes.insert("old/login".to_string(), "components/auth/login".to_string());
        let src = "See [[old/login|Login]] and [[old/login#Flow]].\n| a | [[old/login\\|Login]] |\n```\n[[old/login]]\n```\n[[other]]\n";
        let (out, n) = rewrite_links(src, &fixes);
        assert_eq!(n, 3);
        assert!(out.contains("[[components/auth/login|Login]]"));
        assert!(out.contains("[[components/auth/login#Flow]]"));
        assert!(out.contains("[[components/auth/login\\|Login]]"));
        assert!(
            out.contains("```\n[[old/login]]\n```"),
            "fenced code is left alone"
        );
        assert!(out.contains("[[other]]"));
    }

    #[test]
    fn signal_line_joins_reasons() {
        let s = Signal {
            recommended: true,
            reasons: vec![
                "34% of notes fail current checks".into(),
                "3 note rule(s) are new since the vault was last checked".into(),
            ],
            estimate: Estimate {
                notes: 38,
                new_files: 2,
                batches: 5,
                tokens: 0,
            },
            ..Signal::default()
        };
        let line = signal_line(&s).unwrap();
        assert!(line.starts_with(
            "A reconcile pass is recommended: 34% of notes fail current checks and 3 note rule(s)"
        ));
        assert!(line.contains("About 38 notes and 2 undocumented files in 5 batches"));
    }
}
