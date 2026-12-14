//! The agent side of a reconcile pass.
//!
//! `reconcile next` hands an agent one batch: the notes, the rules each one
//! breaks and the code it needs (a diff when the code moved on). Before it
//! does, it makes the two fixes that need no words: it drafts an At a glance
//! box from the summary and drops `files:` entries for files git deleted.
//!
//! `reconcile done <batch>` checks the agent's work. Validate must show no
//! error, every fact the notes held must survive somewhere in the vault or
//! be named with a reason, no shape finding may remain, and for a new-notes
//! batch every file must now have a note. Then it marks the batch done,
//! records the quality score and, after the last batch, writes the pass to
//! doctrack.toml.
//!
//! `reconcile score`, `reconcile report` and `reconcile facts` serve the
//! review: the score is the evaluator's quality number for any vault, the
//! report is the PR description built from the change log, and facts lists
//! what a vault lost compared with a saved copy.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use dt_index::facts::note_facts;
use dt_index::validate::IssueSeverity;
use dt_index::vault::looks_like_path;
use dt_index::vault_location;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::reconcile::{
    self, Batch, Estimate, Finding, Fix, Plan, PlanOptions, RULES, Scan, VaultConfig, Work,
};

/// The change log, inside the vault. Never committed: the PR description
/// carries its details.
pub const LOG_FILE: &str = ".cache/reconcile-log.json";
/// Copies of a batch's notes as `next` handed them out.
pub const SNAPSHOT_DIR: &str = ".cache/reconcile";
/// Marks words an agent still has to write.
pub const PLACEHOLDER: &str = "TODO(doctrack)";
/// Longest diff handed out per file, in lines.
const DIFF_LINES: usize = 400;
/// The summary limit, the same as the `summary-length` rule.
const SUMMARY_WORDS: usize = 40;

/// Rules the score leaves out: links have their own part, and code moved
/// only resets once the batch is committed.
const UNSCORED: &[&str] = &["code-moved", "broken-link", "broken-link-one-target"];

// ---------------------------------------------------------------------------
// Quality score
// ---------------------------------------------------------------------------

/// The evaluator's quality score, for any vault.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Quality {
    pub notes: usize,
    /// Share of notes passing each rule, in percent.
    pub rules: BTreeMap<String, u32>,
    /// The mean of `rules`.
    pub rules_pct: f64,
    pub notes_with_broken_links: usize,
    /// Share of notes with no broken link.
    pub links_pct: f64,
    pub code_files: usize,
    pub documented_files: usize,
    pub coverage_pct: f64,
    /// 60% rules, 20% links, 20% coverage, out of 100.
    pub score: f64,
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

pub(crate) fn quality_from_scan(scan: &Scan) -> Quality {
    let total = scan.total_notes.max(1);
    let mut rules = BTreeMap::new();
    for r in RULES.iter().filter(|r| !UNSCORED.contains(&r.id)) {
        let failing = scan
            .notes
            .iter()
            .filter(|n| n.findings.iter().any(|f| f.rule == r.id))
            .count();
        rules.insert(
            r.id.to_string(),
            (100 - (failing * 100 / total).min(100)) as u32,
        );
    }
    let rules_pct = if rules.is_empty() {
        100.0
    } else {
        rules.values().map(|&v| v as f64).sum::<f64>() / rules.len() as f64
    };
    let broken = scan
        .notes
        .iter()
        .filter(|n| {
            n.findings
                .iter()
                .any(|f| f.rule == "broken-link" || f.rule == "broken-link-one-target")
        })
        .count();
    let links_pct = 100.0 - broken as f64 * 100.0 / total as f64;
    let documented = scan.code_files.saturating_sub(scan.undocumented.len());
    let coverage_pct = if scan.code_files == 0 {
        100.0
    } else {
        documented as f64 * 100.0 / scan.code_files as f64
    };
    Quality {
        notes: scan.total_notes,
        rules,
        rules_pct: round1(rules_pct),
        notes_with_broken_links: broken,
        links_pct: round1(links_pct),
        code_files: scan.code_files,
        documented_files: documented,
        coverage_pct: round1(coverage_pct),
        score: round1(0.6 * rules_pct + 0.2 * links_pct + 0.2 * coverage_pct),
    }
}

/// `doctrack reconcile score`.
pub fn quality(root: &Path) -> Result<Quality> {
    let vault = vault_location::vault_root(root);
    if !vault.exists() {
        bail!("no vault found; run `doctrack init` first");
    }
    Ok(quality_from_scan(&reconcile::scan(root)?))
}

pub fn format_quality(q: &Quality) -> String {
    let mut out = format!(
        "Quality score: {:.1} out of 100 ({} notes).\n  Rules: {:.1}% of checks pass\n  Links: {:.1}% of notes have no broken link\n  Coverage: {} of {} code files have a note ({:.1}%)\n",
        q.score,
        q.notes,
        q.rules_pct,
        q.links_pct,
        q.documented_files,
        q.code_files,
        q.coverage_pct
    );
    let weak: Vec<_> = q.rules.iter().filter(|(_, v)| **v < 100).collect();
    if !weak.is_empty() {
        out.push_str("\nRules not every note passes:\n");
        for (id, pct) in weak {
            out.push_str(&format!("  {id}: {pct}% pass\n"));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Change log
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Log {
    pub schema: u32,
    pub plan_commit: Option<String>,
    pub started: String,
    pub score_before: Option<f64>,
    pub batches: Vec<LogBatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogBatch {
    pub id: String,
    pub feature: String,
    pub work: Work,
    pub done: String,
    pub notes: Vec<LogNote>,
    /// Files a new-notes batch documented.
    #[serde(default)]
    pub files: Vec<String>,
    /// Notes created during the batch.
    #[serde(default)]
    pub new_notes: Vec<String>,
    #[serde(default)]
    pub glance_drafted: Vec<String>,
    #[serde(default)]
    pub refs_removed: Vec<RefRemoved>,
    #[serde(default)]
    pub removed: Vec<Removed>,
    pub score_before: f64,
    pub score_after: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogNote {
    pub path: String,
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefRemoved {
    pub note: String,
    pub file: String,
    /// The commit that deleted the file.
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    pub fact: String,
    pub reason: String,
}

pub fn read_log(vault: &Path) -> Option<Log> {
    let raw = std::fs::read_to_string(vault.join(LOG_FILE)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(value)? + "\n")?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Facts
// ---------------------------------------------------------------------------

/// Facts the pass must keep. Bullets and headings are left out because
/// shape work rewrites them; the code spans and links inside a bullet still
/// count.
fn kept_fact(fact: &str) -> bool {
    !(fact.starts_with("bullet:")
        || fact.starts_with("heading:")
        || fact == "tags:doctrack/conflicted")
}

/// Indexed file names in the project for missing-path checks.
struct MissingPathChecker<'a> {
    root: &'a Path,
    file_names: HashSet<String>,
}

impl<'a> MissingPathChecker<'a> {
    fn new(root: &'a Path) -> Self {
        let mut file_names = HashSet::new();
        let walker = WalkDir::new(root).into_iter().filter_entry(|e| {
            let name = e.file_name().to_str().unwrap_or("");
            !matches!(name, ".git" | ".doctrack" | "target" | "node_modules")
        });
        for entry in walker.flatten() {
            if entry.file_type().is_file()
                && let Some(name) = entry.file_name().to_str()
            {
                file_names.insert(name.to_string());
            }
        }
        Self { root, file_names }
    }

    /// A code reference to a path that isn't in the project. Pointing a stale
    /// reference at the right file is the fix `stale-file-ref` asks for, so the
    /// old path going away is not a lost fact.
    fn is_missing_path(&self, fact: &str) -> bool {
        let Some(span) = fact.strip_prefix("code:") else {
            return false;
        };
        let span = span.trim().trim_start_matches("./");
        let base = match span.rsplit_once(':') {
            Some((path, line)) if line.parse::<u32>().is_ok() => path,
            _ => span,
        };
        if base.is_empty() || base.contains(char::is_whitespace) {
            return false;
        }
        if base.contains('/') {
            std::path::Path::new(base).extension().is_some() && !self.root.join(base).exists()
        } else {
            looks_like_path(base) && !self.file_names.contains(base)
        }
    }
}

fn facts_of(content: &str) -> BTreeSet<String> {
    note_facts(content)
        .into_iter()
        .filter(|f| kept_fact(f))
        .collect()
}

/// Every Markdown note in a vault, as `(vault-relative path, content)`,
/// skipping the cache and Obsidian's settings.
fn vault_notes(vault: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![vault.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != ".cache" && name != ".obsidian" && name != ".git" {
                    stack.push(path);
                }
            } else if name.ends_with(".md")
                && let Ok(content) = std::fs::read_to_string(&path)
            {
                let rel = path
                    .strip_prefix(vault)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, content));
            }
        }
    }
    out.sort();
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LostFact {
    pub note: String,
    pub fact: String,
}

fn is_generated_note(content: &str) -> bool {
    let (Some(fm), _) = split_note(content) else {
        return false;
    };
    let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(fm) else {
        return false;
    };
    value.get("generated").and_then(|v| v.as_bool()) == Some(true)
}

fn is_generated_overview(rel: &str, content: &str) -> bool {
    let rel = rel.replace('\\', "/");
    (rel == "_overview.md" || rel.ends_with("/_overview.md")) && is_generated_note(content)
}

/// Facts the `before` notes held that no note in the vault holds now. A fact
/// may move to another note, so the whole vault counts.
pub fn lost_facts(before: &[(String, String)], vault: &Path) -> Vec<LostFact> {
    let mut now = BTreeSet::new();
    for (rel, content) in vault_notes(vault) {
        if is_generated_overview(&rel, &content) {
            continue;
        }
        now.extend(facts_of(&content));
    }
    let mut lost = Vec::new();
    for (note, content) in before {
        if is_generated_overview(note, content) {
            continue;
        }
        for fact in facts_of(content) {
            if !now.contains(&fact) {
                lost.push(LostFact {
                    note: note.clone(),
                    fact,
                });
            }
        }
    }
    lost
}

/// `doctrack reconcile facts --before <dir>`: what the vault lost compared
/// with a saved copy of it.
pub fn facts_against(root: &Path, before_dir: &Path) -> Result<Vec<LostFact>> {
    if !before_dir.is_dir() {
        bail!("{} is not a folder", before_dir.display());
    }
    let vault = vault_location::vault_root(root);
    let checker = MissingPathChecker::new(root);
    Ok(lost_facts(&vault_notes(before_dir), &vault)
        .into_iter()
        .filter(|l| !checker.is_missing_path(&l.fact))
        .collect())
}

pub fn format_facts(lost: &Vec<LostFact>) -> String {
    if lost.is_empty() {
        return "OK: every fact in the saved copy is still in the vault.\n".to_string();
    }
    let mut out = format!("{} fact(s) are gone from the vault:\n", lost.len());
    for l in lost {
        out.push_str(&format!("  {}: {}\n", l.note, l.fact));
    }
    out
}

// ---------------------------------------------------------------------------
// Rules as the agent reads them
// ---------------------------------------------------------------------------

pub fn guidance(id: &str) -> &'static str {
    match id {
        "stale-file-ref" => {
            "A file reference names no file. Find where the code went and point the reference there, or remove it and give the reason."
        }
        "broken-link" => {
            "A wikilink points at no note. Point it at the right note, or remove it and give the reason."
        }
        "summary-missing" => {
            "Add a `summary:` property: one sentence of 40 words or fewer that says what the note covers."
        }
        "summary-length" => {
            "Cut the summary to 40 words or fewer. Keep what the note covers and move detail into the body."
        }
        "at-a-glance" => {
            "Open the note with a `> [!abstract] At a glance` box of one to three plain sentences. Where doctrack drafted one, rewrite it and remove TODO(doctrack)."
        }
        "bullet-length" => {
            "Split or trim bullets over 60 words so each holds one idea. Long detail can go in a collapsed `> [!info]-` callout."
        }
        "list-length" => "Split lists over 15 items under headings, or turn them into a table.",
        "duplicate-note" => {
            "Two notes cover the same thing. Merge them into one note and keep every fact."
        }
        "code-moved" => {
            "The code changed since this note was edited. Read the diff and fix every claim the code no longer backs up. The code decides."
        }
        _ => "doctrack fixes this with `doctrack reconcile apply --mechanical`.",
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RuleText {
    pub id: String,
    pub title: String,
    pub guidance: String,
}

// ---------------------------------------------------------------------------
// next
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct NextOptions {
    /// Start the first batch without asking.
    pub yes: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDiff {
    pub file: String,
    /// The commit the note was last edited in.
    pub since: String,
    pub diff: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoteHandout {
    pub path: String,
    pub findings: Vec<Finding>,
    /// doctrack drafted an At a glance box from the summary.
    pub glance_drafted: bool,
    /// `files:` entries dropped because git deleted the file.
    pub refs_removed: Vec<String>,
    /// For a note whose code moved on: the changes since it was edited.
    pub diffs: Vec<FileDiff>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Handout {
    /// `confirm` (nothing started; rerun with --yes), `batch`, or `finished`.
    pub status: String,
    pub resumed: bool,
    pub batch: Option<Batch>,
    pub notes: Vec<NoteHandout>,
    /// Code files to read whole.
    pub read_files: Vec<String>,
    /// For a new-notes batch: the files that need a note.
    pub new_files: Vec<String>,
    pub rules: Vec<RuleText>,
    pub estimate: Estimate,
    /// Batches not yet done, this one included.
    pub remaining: usize,
    pub next_step: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Prep {
    /// A hash of every note as the batch was handed out, so `done` can tell
    /// which notes the agent wrote or changed.
    hashes: BTreeMap<String, String>,
    score_before: f64,
    glance_drafted: Vec<String>,
    refs_removed: Vec<RefRemoved>,
}

fn options_of(plan: &Plan) -> PlanOptions {
    PlanOptions {
        full: plan.full,
        paths: plan.paths.clone(),
        restart: false,
    }
}

fn snapshot_dir(vault: &Path, id: &str) -> PathBuf {
    vault.join(SNAPSHOT_DIR).join(id)
}

fn note_hashes(vault: &Path) -> BTreeMap<String, String> {
    use sha2::{Digest, Sha256};
    vault_notes(vault)
        .into_iter()
        .map(|(rel, c)| (rel, format!("{:x}", Sha256::digest(c.as_bytes()))))
        .collect()
}

/// `doctrack reconcile next`.
pub fn next(root: &Path, opts: &NextOptions) -> Result<Handout> {
    let vault = vault_location::vault_root(root);
    let Some(old) = reconcile::read_plan(&vault) else {
        bail!("no reconcile plan; run `doctrack reconcile plan` first");
    };
    // A finished pass stays finished: a new one starts only with a new
    // `doctrack reconcile plan`, never by running `next` again.
    if !old.batches.is_empty() && old.batches.iter().all(|b| b.status == "done") {
        return Ok(Handout {
            status: "finished".into(),
            resumed: false,
            batch: None,
            notes: Vec::new(),
            read_files: Vec::new(),
            new_files: Vec::new(),
            rules: Vec::new(),
            estimate: old.estimate.clone(),
            remaining: 0,
            next_step:
                "Every batch is done. Run `doctrack reconcile report` for the PR description."
                    .into(),
        });
    }
    // Plan again, so findings for files that changed since are fresh. Started
    // batches keep their notes and status.
    let mut plan = reconcile::plan(root, &options_of(&old))?;
    let remaining = plan.batches.iter().filter(|b| b.status != "done").count();
    let mut handout = Handout {
        status: String::new(),
        resumed: false,
        batch: None,
        notes: Vec::new(),
        read_files: Vec::new(),
        new_files: Vec::new(),
        rules: Vec::new(),
        estimate: plan.estimate.clone(),
        remaining,
        next_step: String::new(),
    };

    let started_batch = plan.batches.iter().position(|b| b.status == "in_progress");
    let idx = match started_batch {
        Some(i) => {
            handout.resumed = true;
            i
        }
        None => {
            let any_done = plan.batches.iter().any(|b| b.status == "done");
            let Some(i) = plan.batches.iter().position(|b| b.status == "pending") else {
                handout.status = "finished".into();
                handout.next_step = if plan.batches.is_empty() {
                    "Nothing to do: no note in scope has a finding.".into()
                } else {
                    "Every batch is done. Run `doctrack reconcile report` for the PR description."
                        .into()
                };
                return Ok(handout);
            };
            if !any_done && !opts.yes {
                handout.status = "confirm".into();
                handout.next_step =
                    "Nothing has started. Run `doctrack reconcile next --yes` to start the first batch."
                        .into();
                return Ok(handout);
            }
            i
        }
    };

    let batch = plan.batches[idx].clone();
    if !handout.resumed {
        // A fresh pass starts a fresh change log.
        if !plan.batches.iter().any(|b| b.status == "done") {
            let log = Log {
                schema: 1,
                plan_commit: plan.commit.clone(),
                started: reconcile::today(),
                score_before: plan.score,
                batches: Vec::new(),
            };
            write_json(&vault.join(LOG_FILE), &log)?;
        }
        let prep = prepare(root, &vault, &plan, &batch)?;
        write_json(&snapshot_dir(&vault, &batch.id).join("prep.json"), &prep)?;
        plan.batches[idx].status = "in_progress".into();
        reconcile::write_plan(&vault, &plan)?;
    }
    let prep: Prep = std::fs::read_to_string(snapshot_dir(&vault, &batch.id).join("prep.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut rule_ids = BTreeSet::new();
    let mut diffed = BTreeSet::new();
    let vault_rel = vault.strip_prefix(root).unwrap_or(&vault).to_path_buf();
    for path in &batch.notes {
        let findings: Vec<Finding> = plan
            .notes
            .iter()
            .find(|n| &n.path == path)
            .map(|n| {
                n.findings
                    .iter()
                    .filter(|f| f.fix == Fix::Judgment)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let mut diffs = Vec::new();
        if findings.iter().any(|f| f.rule == "code-moved") {
            let files: Vec<String> = plan
                .notes
                .iter()
                .find(|n| &n.path == path)
                .map(|n| n.files.clone())
                .unwrap_or_default();
            let note_git = vault_rel.join(path).to_string_lossy().replace('\\', "/");
            if let Some(since) =
                reconcile::git(root, &["log", "-1", "--format=%H", "--", &note_git])
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            {
                for f in files {
                    let Some(d) = reconcile::git(root, &["diff", &since, "--", &f]) else {
                        continue;
                    };
                    if d.trim().is_empty() {
                        continue;
                    }
                    let lines: Vec<&str> = d.lines().collect();
                    let truncated = lines.len() > DIFF_LINES;
                    let diff = lines[..lines.len().min(DIFF_LINES)].join("\n") + "\n";
                    diffed.insert(f.clone());
                    diffs.push(FileDiff {
                        file: f,
                        since: since[..since.len().min(12)].to_string(),
                        diff,
                        truncated,
                    });
                }
            }
        }
        rule_ids.extend(findings.iter().map(|f| f.rule.clone()));
        handout.notes.push(NoteHandout {
            path: path.clone(),
            findings,
            glance_drafted: prep.glance_drafted.contains(path),
            refs_removed: prep
                .refs_removed
                .iter()
                .filter(|r| &r.note == path)
                .map(|r| r.file.clone())
                .collect(),
            diffs,
        });
    }
    match batch.work {
        Work::New => {
            handout.new_files = batch.files.clone();
        }
        Work::Code => {
            handout.read_files = batch
                .files
                .iter()
                .filter(|f| !diffed.contains(*f))
                .cloned()
                .collect();
        }
        Work::Shape => {}
    }
    handout.rules = rule_ids
        .iter()
        .map(|id| RuleText {
            id: id.clone(),
            title: reconcile::rule(id)
                .map(|r| r.title.to_string())
                .unwrap_or_default(),
            guidance: guidance(id).to_string(),
        })
        .collect();
    handout.next_step = match batch.work {
        Work::New => format!(
            "Write a note for these files, with each file in a note's `files:`, then run `doctrack reconcile done {}`.",
            batch.id
        ),
        _ => format!(
            "Fix the notes against the code, then run `doctrack reconcile done {}`. Name any fact you remove with `--removed <fact> <reason>`.",
            batch.id
        ),
    };
    handout.status = "batch".into();
    handout.batch = Some(batch);
    Ok(handout)
}

/// The fixes `next` makes before handing a batch out, and the snapshot of
/// the notes as handed out.
fn prepare(root: &Path, vault: &Path, plan: &Plan, batch: &Batch) -> Result<Prep> {
    let mut prep = Prep {
        score_before: plan.score.unwrap_or(0.0),
        ..Prep::default()
    };
    let snap = snapshot_dir(vault, &batch.id);
    if snap.exists() {
        std::fs::remove_dir_all(&snap)?;
    }
    for rel in &batch.notes {
        let path = vault.join(rel);
        let Ok(mut content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let findings: Vec<&Finding> = plan
            .notes
            .iter()
            .filter(|n| &n.path == rel)
            .flat_map(|n| n.findings.iter())
            .collect();
        let original = content.clone();
        if findings.iter().any(|f| f.rule == "stale-file-ref") {
            let (out, removed) = drop_deleted_files(root, &content);
            content = out;
            prep.refs_removed
                .extend(removed.into_iter().map(|(file, commit)| RefRemoved {
                    note: rel.clone(),
                    file,
                    commit,
                }));
        }
        // Snapshot before draft_glance so temporary draft text or links added
        // by `next` never appear as required existing vault facts in `done`.
        let copy = snap.join("notes").join(rel);
        std::fs::create_dir_all(copy.parent().unwrap())?;
        std::fs::write(copy, &content)?;
        if findings.iter().any(|f| f.rule == "at-a-glance")
            && let Some(out) = draft_glance(&content)
        {
            content = out;
            prep.glance_drafted.push(rel.clone());
        }
        if content != original {
            std::fs::write(&path, &content)
                .with_context(|| format!("writing {}", path.display()))?;
        }
    }
    prep.hashes = note_hashes(vault);
    Ok(prep)
}

/// Drop `files:` entries for files that are gone and that git shows as
/// deleted. Returns the new note and `(file, deleting commit)` pairs.
fn drop_deleted_files(root: &Path, content: &str) -> (String, Vec<(String, String)>) {
    let mut removed = Vec::new();
    let mut out = String::with_capacity(content.len());
    let mut in_fm = false;
    let mut in_files = false;
    for (i, line) in content.split_inclusive('\n').enumerate() {
        let t = line.trim_end();
        if i == 0 && t == "---" {
            in_fm = true;
            out.push_str(line);
            continue;
        }
        if in_fm && t == "---" {
            in_fm = false;
            in_files = false;
            out.push_str(line);
            continue;
        }
        if in_fm {
            if !line.starts_with(' ') && !line.starts_with('-') {
                in_files = t.starts_with("files:");
            } else if in_files && let Some(item) = t.trim_start().strip_prefix("- ") {
                let file = item.trim().trim_matches('"').trim_matches('\'');
                if !file.is_empty()
                    && !root.join(file).exists()
                    && let Some(commit) = reconcile::git(
                        root,
                        &["log", "-1", "--format=%h", "--diff-filter=D", "--", file],
                    )
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                {
                    removed.push((file.to_string(), commit));
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    (out, removed)
}

/// An At a glance box built from the note's summary and feature, placed
/// under its title. Without a summary the box holds the placeholder.
pub fn draft_glance(content: &str) -> Option<String> {
    let (fm, body) = split_note(content);
    if reconcile::has_glance(body) {
        return None;
    }
    let summary = fm.and_then(|f| fm_scalar(f, "summary"));
    let is_feature = fm.and_then(|f| fm_scalar(f, "type")).as_deref() == Some("feature");
    let feature = if is_feature {
        None
    } else {
        fm.and_then(|f| fm_scalar(f, "feature"))
            .map(|f| {
                f.trim_start_matches("[[")
                    .trim_end_matches("]]")
                    .to_string()
            })
            .map(|f| f.split('|').next().unwrap_or("").to_string())
            .filter(|f| !f.is_empty())
    };
    // A summary over the limit is about to be rewritten, so copying it would
    // put the same long text in the body. The agent writes the box instead.
    let mut sentence = match summary {
        Some(s) if !s.is_empty() && s.split_whitespace().count() <= SUMMARY_WORDS => s,
        _ => format!("{PLACEHOLDER}: say in one to three sentences what this note covers."),
    };
    if let Some(f) = feature {
        let name = f.rsplit('/').next().unwrap_or(&f).to_string();
        sentence.push_str(&format!(" Part of [[{f}|{name}]]."));
    }
    let block = format!("> [!abstract] At a glance\n> {sentence}\n\n");

    let head_len = content.len() - body.len();
    let mut lines = body.split_inclusive('\n');
    let mut prefix = String::new();
    let mut consumed = 0usize;
    // Keep leading blank lines and the H1 above the box.
    for line in lines.by_ref() {
        consumed += line.len();
        prefix.push_str(line);
        if line.trim_start().starts_with("# ") {
            break;
        }
        if !line.trim().is_empty() {
            // No H1: put the box first.
            prefix.clear();
            consumed = 0;
            break;
        }
    }
    let rest = &body[consumed..];
    let rest_trimmed = rest.trim_start_matches(['\n', '\r']);
    let mut out = String::with_capacity(content.len() + block.len() + 2);
    out.push_str(&content[..head_len]);
    out.push_str(&prefix);
    if !prefix.is_empty() {
        out.push('\n');
    }
    out.push_str(&block);
    out.push_str(rest_trimmed);
    Some(out)
}

fn split_note(content: &str) -> (Option<&str>, &str) {
    let Some(rest) = content.strip_prefix("---\n") else {
        return (None, content);
    };
    let mut offset = 0;
    for seg in rest.split_inclusive('\n') {
        if seg.trim_end() == "---" {
            return (Some(&rest[..offset]), &rest[offset + seg.len()..]);
        }
        offset += seg.len();
    }
    (None, content)
}

fn fm_scalar(fm: &str, key: &str) -> Option<String> {
    let value: serde_yaml::Value = serde_yaml::from_str(fm).ok()?;
    value.get(key)?.as_str().map(|s| s.trim().to_string())
}

pub fn format_handout(h: &Handout) -> String {
    let mut out = String::new();
    match h.status.as_str() {
        "finished" => {
            out.push_str(&h.next_step);
            out.push('\n');
            return out;
        }
        "confirm" => {
            out.push_str(&format!(
                "This pass covers about {} note(s) and {} new file(s) in {} batch(es), roughly {} tokens of agent work.\n{}\n",
                h.estimate.notes, h.estimate.new_files, h.estimate.batches, h.estimate.tokens, h.next_step
            ));
            return out;
        }
        _ => {}
    }
    let Some(b) = &h.batch else {
        return out;
    };
    let work = match b.work {
        Work::Shape => "shape work: the notes alone",
        Work::Code => "code work: check claims against the code",
        Work::New => "new notes",
    };
    out.push_str(&format!(
        "Batch {} ({}), {}. {} batch(es) left, this one included.{}\n",
        b.id,
        b.feature,
        work,
        h.remaining,
        if h.resumed {
            " Picking up where it stopped."
        } else {
            ""
        }
    ));
    for n in &h.notes {
        out.push_str(&format!("\n{}\n", n.path));
        for f in &n.findings {
            out.push_str(&format!("  - {}: {}\n", f.rule, f.detail));
        }
        if n.glance_drafted {
            out.push_str("  doctrack drafted an At a glance box from the summary; rewrite it.\n");
        }
        for r in &n.refs_removed {
            out.push_str(&format!(
                "  doctrack dropped `{r}` from files: (git deleted it).\n"
            ));
        }
        for d in &n.diffs {
            out.push_str(&format!(
                "  Changes to {} since {}{}:\n",
                d.file,
                d.since,
                if d.truncated { " (cut short)" } else { "" }
            ));
            for line in d.diff.lines() {
                out.push_str(&format!("    {line}\n"));
            }
        }
    }
    if !h.read_files.is_empty() {
        out.push_str("\nRead these code files:\n");
        for f in &h.read_files {
            out.push_str(&format!("  {f}\n"));
        }
    }
    if !h.new_files.is_empty() {
        out.push_str("\nFiles with no note:\n");
        for f in &h.new_files {
            out.push_str(&format!("  {f}\n"));
        }
    }
    if !h.rules.is_empty() {
        out.push_str("\nRules:\n");
        for r in &h.rules {
            out.push_str(&format!("  {}: {}\n", r.id, r.guidance));
        }
    }
    out.push_str(&format!("\n{}\n", h.next_step));
    out
}

// ---------------------------------------------------------------------------
// done
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct DoneOptions {
    pub batch: String,
    /// Facts removed on purpose, each with its reason.
    pub removed: Vec<Removed>,
    /// Mark the batch done even if shape findings remain.
    pub allow_findings: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Remaining {
    pub note: String,
    pub rule: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoneReport {
    pub batch: String,
    pub ok: bool,
    /// Validate errors in the batch's notes or notes written during it.
    pub errors: Vec<String>,
    /// Facts gone from the vault with no reason given.
    pub lost: Vec<LostFact>,
    /// Notes that still hold TODO(doctrack).
    pub placeholders: Vec<String>,
    pub remaining: Vec<Remaining>,
    /// New-notes batch: files that still have no note.
    pub undocumented: Vec<String>,
    pub removed: Vec<Removed>,
    pub score_before: f64,
    pub score_after: Option<f64>,
    pub batches_left: usize,
    pub pass_finished: bool,
    pub next_step: String,
}

fn read_snapshot(dir: &Path) -> Vec<(String, String)> {
    let notes = dir.join("notes");
    vault_notes(&notes)
}

/// `doctrack reconcile done <batch>`.
#[allow(clippy::too_many_lines)]
pub fn done(root: &Path, opts: &DoneOptions) -> Result<DoneReport> {
    let vault = vault_location::vault_root(root);
    let Some(mut plan) = reconcile::read_plan(&vault) else {
        bail!("no reconcile plan; run `doctrack reconcile plan` first");
    };
    let Some(idx) = plan.batches.iter().position(|b| b.id == opts.batch) else {
        bail!("no batch `{}` in the plan", opts.batch);
    };
    let batch = plan.batches[idx].clone();
    match batch.status.as_str() {
        "in_progress" => {}
        "done" => bail!("batch {} is already done", batch.id),
        _ => bail!(
            "batch {} hasn't been handed out; run `doctrack reconcile next`",
            batch.id
        ),
    }
    let snap = snapshot_dir(&vault, &batch.id);
    let prep: Prep = std::fs::read_to_string(snap.join("prep.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let before = read_snapshot(&snap);

    let reasons: BTreeSet<&str> = opts.removed.iter().map(|r| r.fact.as_str()).collect();
    let checker = MissingPathChecker::new(root);
    let lost: Vec<LostFact> = lost_facts(&before, &vault)
        .into_iter()
        .filter(|l| !reasons.contains(l.fact.as_str()) && !checker.is_missing_path(&l.fact))
        .collect();

    // Notes in the batch, plus notes written or changed since it was handed out.
    let before_paths: BTreeSet<&str> = before.iter().map(|(p, _)| p.as_str()).collect();
    let mut touched: BTreeSet<String> = batch.notes.iter().cloned().collect();
    let mut new_notes = Vec::new();
    for (rel, hash) in note_hashes(&vault) {
        match prep.hashes.get(&rel) {
            Some(h) if *h == hash => {}
            Some(_) => {
                touched.insert(rel);
            }
            None => {
                if !before_paths.contains(rel.as_str()) && !is_generated_name(&rel) {
                    new_notes.push(rel.clone());
                }
                touched.insert(rel);
            }
        }
    }

    let placeholders: Vec<String> = touched
        .iter()
        .filter(|rel| {
            std::fs::read_to_string(vault.join(rel)).is_ok_and(|c| c.contains(PLACEHOLDER))
        })
        .cloned()
        .collect();

    let validation = crate::commands::validate(root, None)?;
    let mut errors = Vec::new();
    for r in &validation.results {
        let note = r.note.replace('\\', "/");
        if !touched.contains(&note) {
            continue;
        }
        for i in &r.issues {
            if i.severity == IssueSeverity::Error {
                errors.push(format!("{note}: {}", i.message));
            }
        }
    }

    let scan = reconcile::scan(root)?;
    let active: BTreeSet<&str> = plan.rules.iter().map(String::as_str).collect();
    let mut remaining = Vec::new();
    for n in scan.notes.iter().filter(|n| touched.contains(&n.path)) {
        for f in &n.findings {
            if f.fix == Fix::Judgment && f.rule != "code-moved" && active.contains(f.rule.as_str())
            {
                remaining.push(Remaining {
                    note: n.path.clone(),
                    rule: f.rule.clone(),
                    detail: f.detail.clone(),
                });
            }
        }
    }
    let undocumented: Vec<String> = if batch.work == Work::New {
        batch
            .files
            .iter()
            .filter(|f| scan.undocumented.contains(f))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let ok = errors.is_empty()
        && lost.is_empty()
        && placeholders.is_empty()
        && undocumented.is_empty()
        && (opts.allow_findings || remaining.is_empty());

    let mut report = DoneReport {
        batch: batch.id.clone(),
        ok,
        errors,
        lost,
        placeholders,
        remaining,
        undocumented,
        removed: opts.removed.clone(),
        score_before: prep.score_before,
        score_after: None,
        batches_left: plan.batches.iter().filter(|b| b.status != "done").count(),
        pass_finished: false,
        next_step: String::new(),
    };
    if !ok {
        report.next_step = format!(
            "Fix what's listed, then run `doctrack reconcile done {}` again.",
            batch.id
        );
        return Ok(report);
    }

    let q = quality_from_scan(&scan);
    report.score_after = Some(q.score);
    let mut log = read_log(&vault).unwrap_or_else(|| Log {
        schema: 1,
        plan_commit: plan.commit.clone(),
        started: reconcile::today(),
        score_before: plan.score,
        batches: Vec::new(),
    });
    let rules_of = |path: &str| -> Vec<String> {
        plan.notes
            .iter()
            .find(|n| n.path == path)
            .map(|n| {
                n.findings
                    .iter()
                    .filter(|f| f.fix == Fix::Judgment)
                    .map(|f| f.rule.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    log.batches.retain(|b| b.id != batch.id);
    log.batches.push(LogBatch {
        id: batch.id.clone(),
        feature: batch.feature.clone(),
        work: batch.work,
        done: reconcile::today(),
        notes: batch
            .notes
            .iter()
            .map(|p| LogNote {
                path: p.clone(),
                rules: rules_of(p),
            })
            .collect(),
        files: if batch.work == Work::New {
            batch.files.clone()
        } else {
            Vec::new()
        },
        new_notes,
        glance_drafted: prep.glance_drafted.clone(),
        refs_removed: prep.refs_removed.clone(),
        removed: opts.removed.clone(),
        score_before: prep.score_before,
        score_after: q.score,
    });
    write_json(&vault.join(LOG_FILE), &log)?;

    plan.batches[idx].status = "done".into();
    reconcile::write_plan(&vault, &plan)?;
    let _ = std::fs::remove_dir_all(&snap);

    report.batches_left = plan.batches.iter().filter(|b| b.status != "done").count();
    if report.batches_left == 0 {
        report.pass_finished = true;
        if plan.paths.is_empty() {
            let mut cfg = VaultConfig::read(&vault).unwrap_or_default();
            cfg.rules_version = Some(reconcile::rules_version().to_string());
            cfg.last_pass_date = Some(reconcile::today());
            cfg.last_pass_commit =
                reconcile::git(root, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string());
            cfg.write(&vault)?;
        }
        report.next_step = "Commit this batch. The pass is finished: run `doctrack reconcile report` for the PR description.".into();
    } else {
        report.next_step = format!(
            "Commit this batch as its own commit, then run `doctrack reconcile next`. {} batch(es) left.",
            report.batches_left
        );
    }
    Ok(report)
}

fn is_generated_name(rel: &str) -> bool {
    rel.ends_with("_overview.md") || rel.ends_with("_project.md")
}

pub fn format_done(r: &DoneReport) -> String {
    let mut out = String::new();
    if r.ok {
        out.push_str(&format!(
            "Batch {} is done. Quality score {:.1} before, {:.1} after.\n",
            r.batch,
            r.score_before,
            r.score_after.unwrap_or(r.score_before)
        ));
        for x in &r.remaining {
            out.push_str(&format!(
                "  still open (allowed): {}: {}: {}\n",
                x.note, x.rule, x.detail
            ));
        }
        for x in &r.removed {
            out.push_str(&format!("  removed: {} ({})\n", x.fact, x.reason));
        }
        out.push_str(&r.next_step);
        out.push('\n');
        return out;
    }
    out.push_str(&format!("Batch {} isn't done yet.\n", r.batch));
    if !r.errors.is_empty() {
        out.push_str("\nValidate errors:\n");
        for e in &r.errors {
            out.push_str(&format!("  {e}\n"));
        }
    }
    if !r.lost.is_empty() {
        out.push_str("\nFacts gone from the vault with no reason (put them back, or pass `--removed <fact> <reason>`):\n");
        for l in &r.lost {
            out.push_str(&format!("  {}: {}\n", l.note, l.fact));
        }
    }
    if !r.placeholders.is_empty() {
        out.push_str(&format!("\nNotes that still hold {PLACEHOLDER}:\n"));
        for p in &r.placeholders {
            out.push_str(&format!("  {p}\n"));
        }
    }
    if !r.remaining.is_empty() {
        out.push_str("\nFindings still open:\n");
        for x in &r.remaining {
            out.push_str(&format!("  {}: {}: {}\n", x.note, x.rule, x.detail));
        }
    }
    if !r.undocumented.is_empty() {
        out.push_str("\nFiles that still have no note:\n");
        for f in &r.undocumented {
            out.push_str(&format!("  {f}\n"));
        }
    }
    out.push_str(&format!("\n{}\n", r.next_step));
    out
}

// ---------------------------------------------------------------------------
// report
// ---------------------------------------------------------------------------

/// `doctrack reconcile report`: the PR description, built from the change log.
pub fn report(root: &Path) -> Result<String> {
    let vault = vault_location::vault_root(root);
    let Some(log) = read_log(&vault) else {
        bail!("no reconcile change log; finish a batch with `doctrack reconcile done` first");
    };
    let plan = reconcile::read_plan(&vault);
    let after = log
        .batches
        .last()
        .map(|b| b.score_after)
        .or(log.score_before);
    let notes: usize = log.batches.iter().map(|b| b.notes.len()).sum();
    let files: usize = log.batches.iter().map(|b| b.files.len()).sum();
    let left = plan
        .as_ref()
        .map(|p| p.batches.iter().filter(|b| b.status != "done").count())
        .unwrap_or(0);
    let mut out = String::from("## Reconcile pass\n\n");
    if let (Some(b), Some(a)) = (log.score_before, after) {
        out.push_str(&format!(
            "The quality score went from {b:.1} to {a:.1} out of 100.\n"
        ));
    }
    out.push_str(&format!(
        "This pass fixed {notes} note(s) and documented {files} file(s) in {} batch(es), one commit each.",
        log.batches.len()
    ));
    if left > 0 {
        out.push_str(&format!(" {left} batch(es) are not done yet."));
    }
    out.push_str(" Revert a batch's commit to drop it.\n\n");
    out.push_str("| Batch | Area | Work | Notes | Rules | Score |\n|---|---|---|---|---|---|\n");
    for b in &log.batches {
        let rules: BTreeSet<&str> = b
            .notes
            .iter()
            .flat_map(|n| n.rules.iter().map(String::as_str))
            .collect();
        let work = match b.work {
            Work::Shape => "shape",
            Work::Code => "code",
            Work::New => "new notes",
        };
        let count = if b.work == Work::New {
            format!("{} new", b.new_notes.len())
        } else {
            b.notes.len().to_string()
        };
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {:.1} to {:.1} |\n",
            b.id,
            b.feature,
            work,
            count,
            rules.into_iter().collect::<Vec<_>>().join(", "),
            b.score_before,
            b.score_after
        ));
    }
    let removed: Vec<(&str, &Removed)> = log
        .batches
        .iter()
        .flat_map(|b| b.removed.iter().map(move |r| (b.id.as_str(), r)))
        .collect();
    if !removed.is_empty() {
        out.push_str("\n### Facts removed, with the reason\n\n");
        for (id, r) in removed {
            out.push_str(&format!("- {id}: `{}`: {}\n", r.fact, r.reason));
        }
    }
    let refs: Vec<&RefRemoved> = log.batches.iter().flat_map(|b| &b.refs_removed).collect();
    if !refs.is_empty() {
        out.push_str("\n### References to deleted files\n\n");
        for r in refs {
            out.push_str(&format!(
                "- `{}` dropped from {} (deleted in {})\n",
                r.file, r.note, r.commit
            ));
        }
    }
    let drafted: Vec<&String> = log.batches.iter().flat_map(|b| &b.glance_drafted).collect();
    if !drafted.is_empty() {
        out.push_str(&format!(
            "\ndoctrack drafted the At a glance box in {} note(s) from their summaries before the agent edited them.\n",
            drafted.len()
        ));
    }
    let mut new_notes: Vec<&String> = log.batches.iter().flat_map(|b| &b.new_notes).collect();
    new_notes.sort();
    if !new_notes.is_empty() {
        out.push_str("\n### New notes\n\n");
        for n in new_notes {
            out.push_str(&format!("- {n}\n"));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glance_goes_under_the_title_with_the_summary() {
        let note = "---\nsummary: Handles login.\nfeature: \"[[features/auth]]\"\n---\n# Login\n\n## Overview\n\nText.\n";
        let out = draft_glance(note).unwrap();
        assert!(out.contains(
            "# Login\n\n> [!abstract] At a glance\n> Handles login. Part of [[features/auth|auth]].\n\n## Overview"
        ));
        assert!(draft_glance(&out).is_none(), "a second draft adds nothing");
    }

    #[test]
    fn glance_without_a_summary_holds_the_placeholder() {
        let out = draft_glance("---\ntype: component\n---\n# A\n\nBody.\n").unwrap();
        assert!(out.contains(PLACEHOLDER));
        assert!(out.ends_with("Body.\n"));
    }

    #[test]
    fn glance_from_a_summary_over_the_limit_holds_the_placeholder() {
        let long = "word ".repeat(41);
        let out = draft_glance(&format!(
            "---\nsummary: {}\n---\n# A\n\nBody.\n",
            long.trim()
        ))
        .unwrap();
        assert!(out.contains(PLACEHOLDER), "{out}");
        let body = out.split("At a glance").nth(1).unwrap();
        assert!(
            !body.contains("word word"),
            "the long summary stays out of the box"
        );
    }

    #[test]
    fn feature_notes_do_not_get_a_self_link_in_draft_glance() {
        let note = "---\ntype: feature\nfeature: editor-and-languages\nsummary: Provides the IDE.\n---\n# Editor and Languages\n\nBody.\n";
        let out = draft_glance(note).unwrap();
        assert!(out.contains("> [!abstract] At a glance\n> Provides the IDE.\n"));
        assert!(!out.contains("Part of [["), "{out}");
    }

    #[test]
    fn a_reference_to_a_missing_path_is_not_a_fact_to_keep() {
        let root = std::env::temp_dir().join(format!("dt-missing-path-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/a.rs"), "").unwrap();
        let checker = MissingPathChecker::new(&root);
        assert!(checker.is_missing_path("code:src/gone.rs"));
        assert!(checker.is_missing_path("code:src/gone.rs:42"));
        assert!(!checker.is_missing_path("code:src/a.rs"));
        assert!(
            !checker.is_missing_path("code:a.rs"),
            "existing bare filename is kept"
        );
        assert!(
            checker.is_missing_path("code:gone.rs"),
            "bare filename matching no file in project is stale"
        );
        assert!(!checker.is_missing_path("code:login()"), "not a path");
        assert!(
            !checker.is_missing_path("row:src/gone.rs"),
            "only code references"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn bullets_and_headings_may_change_but_code_and_links_may_not() {
        assert!(!kept_fact("bullet:Some long sentence"));
        assert!(!kept_fact("heading:Overview"));
        assert!(kept_fact("code:src/a.rs"));
        assert!(kept_fact("link:features/auth"));
        assert!(kept_fact("files:src/a.rs"));
        assert!(kept_fact("row:`login` | src/a.rs"));
    }

    #[test]
    fn generated_overviews_are_skipped_in_lost_facts() {
        let dir = std::env::temp_dir().join(format!("dt-lost-gen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("features")).unwrap();
        std::fs::create_dir_all(dir.join("notes")).unwrap();

        let gen_before = "---\ntype: overview\ngenerated: true\n---\n# Features\n\n| Note | Summary |\n|---|---|\n| [Auth](./auth.md) | Old summary |\n";
        let gen_now = "---\ntype: overview\ngenerated: true\n---\n# Features\n\n| Note | Summary |\n|---|---|\n| [Auth](./auth.md) | New summary |\n";
        let gen_with_leaked =
            "---\ntype: overview\ngenerated: true\n---\n# Notes\n\nMentions `stale_secret()`.\n";
        let user_before = "---\ntype: overview\n---\n# Notes\n\nKeep `user_fact()`.\n";
        let user_now = "---\ntype: overview\n---\n# Notes\n\nRewritten.\n";
        let real_before = "---\ntype: feature\n---\n# Auth\n\nCalls `stale_secret()`.\n";
        let real_now = "---\ntype: feature\n---\n# Auth\n\nCalls something else.\n";

        std::fs::write(dir.join("features/_overview.md"), gen_now).unwrap();
        std::fs::write(dir.join("_overview.md"), gen_with_leaked).unwrap();
        std::fs::write(dir.join("notes/_overview.md"), user_now).unwrap();
        std::fs::write(dir.join("features/auth.md"), real_now).unwrap();

        let before = vec![
            ("features/_overview.md".to_string(), gen_before.to_string()),
            ("notes/_overview.md".to_string(), user_before.to_string()),
            ("features/auth.md".to_string(), real_before.to_string()),
        ];
        let lost = lost_facts(&before, &dir);
        let items: Vec<(&str, &str)> = lost
            .iter()
            .map(|l| (l.note.as_str(), l.fact.as_str()))
            .collect();
        assert!(
            !items.iter().any(|(n, _)| *n == "features/_overview.md"),
            "generated overview row diffs should be skipped: {items:?}"
        );
        assert!(
            items.contains(&("notes/_overview.md", "code:user_fact()")),
            "user-authored _overview.md facts must still count: {items:?}"
        );
        assert!(
            items.contains(&("features/auth.md", "code:stale_secret()")),
            "facts removed from real notes cannot hide inside generated overviews: {items:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
