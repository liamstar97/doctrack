//! The git merge driver for vault notes.
//!
//! It applies every merge rule that needs no judgment and never writes git
//! conflict markers. What it can't settle goes into a conflict block in the
//! note (see [`dt_index::conflict`]) and a ledger entry under
//! `.doctrack/.conflicts/`, so the merge completes with both versions kept.
//!
//! Rules, in the order the conflict table of the 4.2 design lists them:
//!
//! - `doctrack_version` and `last_updated` take the higher version and the
//!   later date.
//! - Status takes what the code shows when the note's files are gone at the
//!   merged commit, and otherwise the more cautious status.
//! - List fields merge as sets and honor a deletion made on one side.
//! - A body section changed on one side takes that side.
//! - Lines both sides added to the same spot are all kept, ours first, with
//!   exact duplicates removed.
//! - Table rows and keyed bullets merge by key. A row both sides changed
//!   keeps ours in place and gets a conflict block.
//! - Prose or a field both sides rewrote gets a conflict block.
//! - A generated note (`generated: true`) never has its text merged. It keeps
//!   our body and gets a ledger entry asking for a rebuild.
//!
//! As a last check, every fact either side added must still be in the result
//! (see [`dt_index::facts`]). If one is missing, the driver keeps both full
//! versions in a block rather than drop it.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use dt_index::conflict::{self, ConflictSide, LedgerEntry};
use serde_yaml::{Mapping, Value};

/// What a run of the merge driver did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MergeOutcome {
    /// Conflicts kept as blocks or ledger entries. The merge still succeeds.
    pub conflicts: Vec<NoteConflict>,
    /// Ledger files written.
    pub ledger_paths: Vec<PathBuf>,
}

/// Who wrote each side of a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideInfo {
    pub label: String,
    pub commit: Option<String>,
}

impl SideInfo {
    pub fn new(label: &str, commit: Option<&str>) -> Self {
        Self {
            label: label.to_string(),
            commit: commit.map(str::to_string),
        }
    }
}

/// The note being merged and where each side came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeContext {
    /// Note path relative to the vault root, used in conflict ids.
    pub note: String,
    pub ours: SideInfo,
    pub theirs: SideInfo,
}

/// Answers questions about the code at the merged commit.
pub trait CodeOracle {
    /// Whether `path` exists at the merged commit, or `None` when it can't
    /// tell.
    fn exists_after_merge(&self, path: &str) -> Option<bool>;
}

/// An oracle that knows nothing, so every code question falls through to
/// the next rule.
pub struct NoOracle;

impl CodeOracle for NoOracle {
    fn exists_after_merge(&self, _path: &str) -> Option<bool> {
        None
    }
}

/// Reads file presence from the three commits of a running git merge.
pub struct GitOracle {
    root: PathBuf,
    base: Option<String>,
    ours: String,
    theirs: String,
}

impl GitOracle {
    fn exists_at(&self, commit: &str, path: &str) -> bool {
        Command::new("git")
            .args(["cat-file", "-e", &format!("{commit}:{path}")])
            .current_dir(&self.root)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

impl CodeOracle for GitOracle {
    fn exists_after_merge(&self, path: &str) -> Option<bool> {
        let o = self.exists_at(&self.ours, path);
        let t = self.exists_at(&self.theirs, path);
        let b = match &self.base {
            Some(b) => self.exists_at(b, path),
            None => return (o == t).then_some(o),
        };
        // A side that left the path alone takes the other side's change.
        Some(if o == b { t } else { o })
    }
}

/// One part of a note the driver couldn't settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteConflict {
    pub id: String,
    pub part: String,
    pub rule: String,
    pub reason: String,
    pub base: Option<String>,
    pub ours: String,
    pub theirs: String,
    /// False when the note holds no block for it, as for a generated note
    /// waiting for a rebuild.
    pub has_block: bool,
}

/// The merged note and what it couldn't settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteMerge {
    pub content: String,
    pub conflicts: Vec<NoteConflict>,
    /// One line per decision worth reporting, such as which status won.
    pub decisions: Vec<String>,
}

/// Entry point for git's custom merge driver (`%O %A %B [%P]`). Merges
/// `base`, `ours` and `theirs`, writes the result to `ours_path`, and writes
/// a ledger entry for each conflict it kept.
pub fn run_merge_driver(
    base_path: &Path,
    ours_path: &Path,
    theirs_path: &Path,
    display_path: Option<&str>,
) -> Result<MergeOutcome> {
    let base = fs::read_to_string(base_path)
        .with_context(|| format!("reading base file {}", base_path.display()))?;
    let ours = fs::read_to_string(ours_path)
        .with_context(|| format!("reading ours file {}", ours_path.display()))?;
    let theirs = fs::read_to_string(theirs_path)
        .with_context(|| format!("reading theirs file {}", theirs_path.display()))?;

    let root = git_out(&["rev-parse", "--show-toplevel"], None).map(PathBuf::from);
    let display = display_path.unwrap_or("note.md").replace('\\', "/");
    let note = display
        .strip_prefix(".doctrack/")
        .unwrap_or(&display)
        .to_string();
    let ours_commit = git_out(&["rev-parse", "HEAD"], root.as_deref());
    let ours_label = git_out(&["symbolic-ref", "--short", "-q", "HEAD"], root.as_deref())
        .unwrap_or_else(|| "HEAD".to_string());
    let (theirs_label, theirs_commit) = theirs_from_env(ours_commit.as_deref());
    let ctx = MergeContext {
        note,
        ours: SideInfo::new(&ours_label, ours_commit.as_deref()),
        theirs: SideInfo::new(&theirs_label, theirs_commit.as_deref()),
    };

    let oracle: Box<dyn CodeOracle> = match (&root, &ours_commit, &theirs_commit) {
        (Some(root), Some(o), Some(t)) => Box::new(GitOracle {
            root: root.clone(),
            base: git_out(&["merge-base", o, t], Some(root)),
            ours: o.clone(),
            theirs: t.clone(),
        }),
        _ => Box::new(NoOracle),
    };

    let base_opt = (!base.is_empty()).then_some(base.as_str());
    let merged = merge_note(base_opt, &ours, &theirs, &ctx, oracle.as_ref());
    fs::write(ours_path, &merged.content)
        .with_context(|| format!("writing merged output to {}", ours_path.display()))?;

    let mut outcome = MergeOutcome {
        conflicts: merged.conflicts.clone(),
        ledger_paths: Vec::new(),
    };
    if !merged.conflicts.is_empty() {
        let vault_root = root.unwrap_or_else(|| PathBuf::from(".")).join(".doctrack");
        let created = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        for c in &merged.conflicts {
            let entry = ledger_entry(&ctx, c, &created);
            outcome
                .ledger_paths
                .push(conflict::write_ledger_entry(&vault_root, &entry)?);
        }
        let parts: Vec<String> = merged
            .conflicts
            .iter()
            .map(|c| format!("{} ({})", conflict::part_title(&c.part), c.id))
            .collect();
        eprintln!(
            "doctrack: kept {} conflict(s) in {display} with both versions: {}. Run `doctrack resolve --list` to settle them.",
            merged.conflicts.len(),
            parts.join(", ")
        );
    }
    for d in &merged.decisions {
        eprintln!("doctrack: {display}: {d}");
    }
    Ok(outcome)
}

fn git_out(args: &[&str], dir: Option<&Path>) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(args);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Git names the other side of a merge in a `GITHEAD_<sha>=<name>`
/// environment variable while drivers run.
fn theirs_from_env(ours_commit: Option<&str>) -> (String, Option<String>) {
    let mut found: Vec<(String, String)> = std::env::vars()
        .filter_map(|(k, v)| k.strip_prefix("GITHEAD_").map(|sha| (sha.to_string(), v)))
        .filter(|(sha, _)| Some(sha.as_str()) != ours_commit && sha.len() >= 7)
        .collect();
    found.sort();
    match found.into_iter().next() {
        Some((sha, name)) => (name, Some(sha)),
        None => ("theirs".to_string(), None),
    }
}

fn ledger_entry(ctx: &MergeContext, c: &NoteConflict, created: &str) -> LedgerEntry {
    LedgerEntry {
        schema: conflict::LEDGER_SCHEMA,
        id: c.id.clone(),
        note: ctx.note.clone(),
        part: c.part.clone(),
        rule: c.rule.clone(),
        created: created.to_string(),
        base: c.base.clone(),
        ours: ConflictSide {
            label: ctx.ours.label.clone(),
            commit: ctx.ours.commit.clone(),
            text: c.ours.clone(),
        },
        theirs: ConflictSide {
            label: ctx.theirs.label.clone(),
            commit: ctx.theirs.commit.clone(),
            text: c.theirs.clone(),
        },
        status: "open".to_string(),
        attempts: 0,
        deferrals: Vec::new(),
        reason: c.reason.clone(),
    }
}

/// Collects conflicts while a note is merged and renders their blocks.
struct Conflicts<'a> {
    ctx: &'a MergeContext,
    list: Vec<NoteConflict>,
}

impl<'a> Conflicts<'a> {
    fn new(ctx: &'a MergeContext) -> Self {
        Self {
            ctx,
            list: Vec::new(),
        }
    }

    /// Record a conflict and return its block, ending in a newline.
    fn block(
        &mut self,
        part: &str,
        rule: &str,
        reason: &str,
        base: Option<String>,
        ours: String,
        theirs: String,
    ) -> String {
        let id = conflict::conflict_id(&self.ctx.note, part, &ours, &theirs);
        let block = conflict::render_conflict_block(
            &id,
            part,
            &ConflictSide {
                label: self.ctx.ours.label.clone(),
                commit: self.ctx.ours.commit.clone(),
                text: ours.clone(),
            },
            &ConflictSide {
                label: self.ctx.theirs.label.clone(),
                commit: self.ctx.theirs.commit.clone(),
                text: theirs.clone(),
            },
        );
        self.push(part, rule, reason, base, ours, theirs, id, true);
        block
    }

    /// Record a conflict that gets no block in the note.
    fn ledger_only(
        &mut self,
        part: &str,
        rule: &str,
        reason: &str,
        base: Option<String>,
        ours: String,
        theirs: String,
    ) {
        let id = conflict::conflict_id(&self.ctx.note, part, &ours, &theirs);
        self.push(part, rule, reason, base, ours, theirs, id, false);
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        part: &str,
        rule: &str,
        reason: &str,
        base: Option<String>,
        ours: String,
        theirs: String,
        id: String,
        has_block: bool,
    ) {
        if self.list.iter().any(|c| c.id == id) {
            return;
        }
        self.list.push(NoteConflict {
            id,
            part: part.to_string(),
            rule: rule.to_string(),
            reason: reason.to_string(),
            base,
            ours,
            theirs,
            has_block,
        });
    }
}

/// Merge one vault note. Never fails and never writes conflict markers.
pub fn merge_note(
    base: Option<&str>,
    ours: &str,
    theirs: &str,
    ctx: &MergeContext,
    oracle: &dyn CodeOracle,
) -> NoteMerge {
    let trivial = |content: &str| NoteMerge {
        content: content.to_string(),
        conflicts: Vec::new(),
        decisions: Vec::new(),
    };
    if ours == theirs || base == Some(theirs) {
        return trivial(ours);
    }
    if base == Some(ours) {
        return trivial(theirs);
    }

    let parsed = (|| {
        let (o_raw, o_body) = split_frontmatter(ours)?;
        let (t_raw, t_body) = split_frontmatter(theirs)?;
        let o_map = parse_yaml_mapping(o_raw)?;
        let t_map = parse_yaml_mapping(t_raw)?;
        let (b_map, b_body) = match base {
            None => (Mapping::new(), None),
            Some(b) => {
                let (b_raw, b_body) = split_frontmatter(b)?;
                (parse_yaml_mapping(b_raw)?, Some(b_body))
            }
        };
        Some((b_map, b_body, o_map, o_body, t_map, t_body))
    })();

    let mut conflicts = Conflicts::new(ctx);
    let mut decisions = Vec::new();
    let Some((b_map, b_body, o_map, o_body, t_map, t_body)) = parsed else {
        let content = merge_unparsed(base, ours, theirs, &mut conflicts);
        return NoteMerge {
            content,
            conflicts: conflicts.list,
            decisions,
        };
    };

    let (mut merged_map, field_conflicts) = merge_frontmatter_mappings(&b_map, &o_map, &t_map);
    let mut field_blocks = String::new();
    // Facts dropped on purpose by a rule, such as the losing status tag.
    let mut removed: Vec<String> = Vec::new();
    for fc in field_conflicts {
        if fc.key == "generated_hash" || fc.key == "status" {
            // Settled below with the body and the status rule.
            continue;
        }
        let render = |v: &Option<Value>| -> String {
            v.as_ref()
                .map(|v| {
                    let mut m = Mapping::new();
                    m.insert(Value::String(fc.key.clone()), v.clone());
                    format_frontmatter_yaml(&m)
                })
                .unwrap_or_default()
        };
        field_blocks.push_str(&conflicts.block(
            &format!("field:{}", fc.key),
            "field",
            &format!("Both branches changed `{}` in different ways.", fc.key),
            fc.base.as_ref().map(|_| render(&fc.base)),
            render(&fc.ours),
            render(&fc.theirs),
        ));
        field_blocks.push('\n');
    }

    if let Some(block) = settle_status(
        &b_map,
        &o_map,
        &t_map,
        &mut merged_map,
        oracle,
        &mut conflicts,
        &mut decisions,
        &mut removed,
    ) {
        field_blocks.push_str(&block);
        field_blocks.push('\n');
    }

    let generated = is_generated(&o_map) || is_generated(&t_map);
    let body = if generated {
        let (body, from) = merge_generated_body(b_body, o_body, t_body, &mut conflicts);
        let hash_key = Value::String("generated_hash".to_string());
        let hash = match from {
            Side::Theirs => t_map.get(&hash_key),
            Side::Ours => o_map.get(&hash_key),
        };
        match hash {
            Some(h) => {
                merged_map.insert(hash_key, h.clone());
            }
            None => {
                merged_map.remove(&hash_key);
            }
        }
        body
    } else {
        merge_body(b_body, o_body, t_body, &mut conflicts)
    };

    let mut content = String::new();
    content.push_str("---\n");
    content.push_str(&format_frontmatter_yaml(&merged_map));
    content.push_str("---\n");
    content.push_str(&field_blocks);
    content.push_str(&body);

    // Last check: nothing either side added may go missing. Generated notes
    // are exempt, since their text is rebuilt rather than merged and the
    // ledger keeps both sides.
    if !generated {
        let missing = dt_index::facts::missing_facts(base, ours, theirs, &content, &removed);
        if !missing.is_empty() {
            let mut conflicts = Conflicts::new(ctx);
            let block = conflicts.block(
                "note",
                "coverage",
                &format!(
                    "A merge of the parts would have lost {} fact(s), such as `{}`, so doctrack kept both full versions.",
                    missing.len(),
                    missing[0]
                ),
                base.map(str::to_string),
                ours.to_string(),
                theirs.to_string(),
            );
            return NoteMerge {
                content: insert_after_frontmatter(ours, &block),
                conflicts: conflicts.list,
                decisions: Vec::new(),
            };
        }
    }

    NoteMerge {
        content,
        conflicts: conflicts.list,
        decisions,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Ours,
    Theirs,
}

fn is_generated(map: &Mapping) -> bool {
    match map.get(Value::String("generated".to_string())) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.as_str(), "true" | "yes"),
        _ => false,
    }
}

/// A generated note's body is never merged as text. One-sided changes win;
/// when both sides changed it, ours stays and the ledger asks for a rebuild.
fn merge_generated_body(
    base: Option<&str>,
    ours: &str,
    theirs: &str,
    conflicts: &mut Conflicts,
) -> (String, Side) {
    if ours == theirs || base == Some(theirs) {
        return (ours.to_string(), Side::Ours);
    }
    if base == Some(ours) {
        return (theirs.to_string(), Side::Theirs);
    }
    conflicts.ledger_only(
        "note",
        "generated",
        "Both branches changed a generated note. Rebuild it from the merged code.",
        base.map(str::to_string),
        ours.to_string(),
        theirs.to_string(),
    );
    (ours.to_string(), Side::Ours)
}

/// Frontmatter on some side doesn't parse. Merge the whole file as lines
/// and, when that conflicts, keep ours with both full versions in a block.
fn merge_unparsed(
    base: Option<&str>,
    ours: &str,
    theirs: &str,
    conflicts: &mut Conflicts,
) -> String {
    if let Some(b) = base {
        let bl = lines_of(b);
        let ol = lines_of(ours);
        let tl = lines_of(theirs);
        if let Some(merged) = diff3(&bl, &ol, &tl, |l: &String| l.trim().is_empty()) {
            return join_lines(&merged, ours.ends_with('\n'));
        }
    }
    let block = conflicts.block(
        "note",
        "malformed-frontmatter",
        "The frontmatter on one side doesn't parse, so doctrack couldn't merge the note part by part and kept both versions.",
        base.map(str::to_string),
        ours.to_string(),
        theirs.to_string(),
    );
    let mut out = ours.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&block);
    out
}

/// Put a block right after the frontmatter, or at the top when there is none.
fn insert_after_frontmatter(content: &str, block: &str) -> String {
    match split_frontmatter(content) {
        Some((raw, body)) => format!("---\n{raw}---\n{block}\n{body}"),
        None => format!("{block}\n{content}"),
    }
}

const RETIRED: &[&str] = &["deprecated", "superseded", "rejected", "stale", "archived"];

/// Lower is more cautious: retired, then draft, then everything else.
fn caution_rank(status: &str) -> u8 {
    if RETIRED.contains(&status) {
        0
    } else if matches!(status, "draft" | "proposed" | "wip") {
        1
    } else {
        2
    }
}

/// A note's status: the `status` field, or else its `doctrack/status/*` tag.
fn note_status(map: &Mapping) -> Option<String> {
    if let Some(s) = map
        .get(Value::String("status".to_string()))
        .and_then(Value::as_str)
    {
        return Some(s.to_string());
    }
    status_tags(map).into_iter().next()
}

fn status_tags(map: &Mapping) -> Vec<String> {
    match map.get(Value::String("tags".to_string())) {
        Some(Value::Sequence(seq)) => seq
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|t| t.strip_prefix("doctrack/status/"))
            // `conflicted` marks an open conflict flag, not the note's status.
            .filter(|t| *t != "conflicted")
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// When both sides changed the status differently, pick one and write it to
/// the `status` field and the status tag. Returns a conflict block when no
/// rule can pick.
#[allow(clippy::too_many_arguments)]
fn settle_status(
    base: &Mapping,
    ours: &Mapping,
    theirs: &Mapping,
    merged: &mut Mapping,
    oracle: &dyn CodeOracle,
    conflicts: &mut Conflicts,
    decisions: &mut Vec<String>,
    removed: &mut Vec<String>,
) -> Option<String> {
    let b = note_status(base);
    let (Some(o), Some(t)) = (note_status(ours), note_status(theirs)) else {
        return None;
    };
    if o == t || b.as_deref() == Some(o.as_str()) || b.as_deref() == Some(t.as_str()) {
        // At most one side changed it. Field and tag merges already took
        // that side; only a tag list holding both needs tidying.
        let winner = if b.as_deref() == Some(o.as_str()) {
            t
        } else {
            o
        };
        if status_tags(merged).len() > 1 {
            set_status(merged, &winner);
        }
        // The side that changed the status replaced the old one.
        if let Some(old) = &b {
            removed.push(format!("tags:doctrack/status/{old}"));
        }
        return None;
    }

    let files: Vec<String> = match merged.get(Value::String("files".to_string())) {
        Some(Value::Sequence(seq)) => seq
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    };
    let code_gone = !files.is_empty()
        && files
            .iter()
            .all(|f| oracle.exists_after_merge(f) == Some(false));

    let o_retired = RETIRED.contains(&o.as_str());
    let t_retired = RETIRED.contains(&t.as_str());
    let loser_tag = |w: &str| {
        let l = if w == o { &t } else { &o };
        format!("tags:doctrack/status/{l}")
    };
    let pick = if code_gone && o_retired != t_retired {
        let w = if o_retired { o.clone() } else { t.clone() };
        decisions.push(format!(
            "status: took `{w}` over `{}` because none of the note's files exist at the merged commit",
            if o_retired { &t } else { &o }
        ));
        Some(w)
    } else if caution_rank(&o) != caution_rank(&t) {
        let w = if caution_rank(&o) < caution_rank(&t) {
            o.clone()
        } else {
            t.clone()
        };
        decisions.push(format!(
            "status: took `{w}`, the more cautious of `{o}` and `{t}`, because the code doesn't settle it"
        ));
        Some(w)
    } else {
        None
    };

    match pick {
        Some(w) => {
            set_status(merged, &w);
            removed.push(loser_tag(&w));
            None
        }
        None => {
            set_status(merged, &o);
            // The block keeps their status.
            removed.push(format!("tags:doctrack/status/{t}"));
            Some(conflicts.block(
                "field:status",
                "status",
                &format!(
                    "Both branches changed the status, to `{o}` and `{t}`, and neither the code nor the caution order settles it."
                ),
                b.map(|s| format!("status: {s}\n")),
                format!("status: {o}\n"),
                format!("status: {t}\n"),
            ))
        }
    }
}

/// Write `status` into the field (when the note has one) and leave exactly
/// one `doctrack/status/*` tag.
pub(crate) fn set_status(merged: &mut Mapping, status: &str) {
    let key = Value::String("status".to_string());
    if merged.contains_key(&key) {
        merged.insert(key, Value::String(status.to_string()));
    }
    let tags_key = Value::String("tags".to_string());
    if let Some(Value::Sequence(seq)) = merged.get_mut(&tags_key) {
        let is_status_tag = |v: &Value| {
            v.as_str().is_some_and(|t| {
                t.starts_with("doctrack/status/") && t != crate::resolve::CONFLICTED_TAG
            })
        };
        let Some(first) = seq.iter().position(is_status_tag) else {
            return;
        };
        let wanted = Value::String(format!("doctrack/status/{status}"));
        let mut out = Vec::with_capacity(seq.len());
        for (i, v) in seq.iter().enumerate() {
            let is_status = is_status_tag(v);
            if i == first {
                out.push(wanted.clone());
            } else if !is_status {
                out.push(v.clone());
            }
        }
        *seq = out;
    }
}

// ---------------------------------------------------------------------------
// Frontmatter merge
// ---------------------------------------------------------------------------

pub(crate) fn split_frontmatter(content: &str) -> Option<(&str, &str)> {
    let rest = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))?;

    let mut offset = 0usize;
    for segment in rest.split_inclusive('\n') {
        let trimmed = segment.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            let fm_raw = &rest[..offset];
            let body = &rest[offset + segment.len()..];
            return Some((fm_raw, body));
        }
        offset += segment.len();
    }
    None
}

pub(crate) fn parse_yaml_mapping(raw: &str) -> Option<Mapping> {
    if raw.trim().is_empty() {
        return Some(Mapping::new());
    }
    let val: Value = serde_yaml::from_str(raw).ok()?;
    match val {
        Value::Mapping(m) => Some(m),
        Value::Null => Some(Mapping::new()),
        _ => None,
    }
}

/// A frontmatter field both branches changed in different ways.
#[derive(Debug, Clone)]
struct FieldConflict {
    key: String,
    base: Option<Value>,
    ours: Option<Value>,
    theirs: Option<Value>,
}

/// Merge frontmatter key by key. Fields that need judgment keep our value
/// (or theirs when we removed the field) and come back as conflicts.
fn merge_frontmatter_mappings(
    base: &Mapping,
    ours: &Mapping,
    theirs: &Mapping,
) -> (Mapping, Vec<FieldConflict>) {
    let mut ordered_keys: Vec<Value> = Vec::new();
    for k in ours.keys() {
        ordered_keys.push(k.clone());
    }
    for k in theirs.keys() {
        if !ordered_keys.contains(k) {
            ordered_keys.push(k.clone());
        }
    }

    let mut merged = Mapping::new();
    let mut conflicts = Vec::new();
    for key in ordered_keys {
        let b = base.get(&key);
        let o = ours.get(&key);
        let t = theirs.get(&key);
        let key_str = key.as_str().unwrap_or("");

        let resolved: Option<Option<Value>> = match key_str {
            "doctrack_version" => resolve_semver_field(b, o, t),
            "last_updated" => resolve_date_field(b, o, t),
            "tags" => resolve_string_list_field(b, o, t, normalize_tag),
            "files" | "related_features" | "implementors" | "consumers" => {
                resolve_string_list_field(b, o, t, |s| s.to_string())
            }
            _ => try_resolve_any_string_list(b, o, t, |s| s.to_string())
                .or_else(|| resolve_3way_value(b, o, t)),
        };

        match resolved {
            Some(Some(val)) => {
                merged.insert(key, val);
            }
            Some(None) => {}
            None => {
                conflicts.push(FieldConflict {
                    key: key_str.to_string(),
                    base: b.cloned(),
                    ours: o.cloned(),
                    theirs: t.cloned(),
                });
                if let Some(keep) = o.or(t) {
                    merged.insert(key, keep.clone());
                }
            }
        }
    }

    (merged, conflicts)
}

fn resolve_3way_value(
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
) -> Option<Option<Value>> {
    if ours == theirs {
        return Some(ours.cloned());
    }
    if ours == base {
        return Some(theirs.cloned());
    }
    if theirs == base {
        return Some(ours.cloned());
    }
    None
}

fn value_as_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches('v');
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn resolve_semver_field(
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
) -> Option<Option<Value>> {
    match (
        ours.and_then(value_as_string),
        theirs.and_then(value_as_string),
    ) {
        (Some(os), Some(ts)) => match (parse_semver_tuple(&os), parse_semver_tuple(&ts)) {
            (Some(ov), Some(tv)) => {
                if ov >= tv {
                    Some(Some(Value::String(os)))
                } else {
                    Some(Some(Value::String(ts)))
                }
            }
            _ => resolve_3way_value(base, ours, theirs),
        },
        _ => resolve_3way_value(base, ours, theirs),
    }
}

fn is_iso_date(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

fn resolve_date_field(
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
) -> Option<Option<Value>> {
    match (
        ours.and_then(value_as_string),
        theirs.and_then(value_as_string),
    ) {
        (Some(os), Some(ts)) if is_iso_date(&os) && is_iso_date(&ts) => {
            if os >= ts {
                Some(Some(Value::String(os)))
            } else {
                Some(Some(Value::String(ts)))
            }
        }
        _ => resolve_3way_value(base, ours, theirs),
    }
}

fn normalize_tag(tag: &str) -> String {
    if tag == "doctrack/audience/claude" {
        "doctrack/audience/agent".to_string()
    } else {
        tag.to_string()
    }
}

fn extract_string_list(val: Option<&Value>, normalize: fn(&str) -> String) -> Option<Vec<String>> {
    let Some(v) = val else {
        return Some(Vec::new());
    };
    let Value::Sequence(seq) = v else {
        return None;
    };
    let mut out = Vec::with_capacity(seq.len());
    for item in seq {
        let s = value_as_string(item)?;
        out.push(normalize(&s));
    }
    Some(out)
}

fn resolve_string_list_field(
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
    normalize: fn(&str) -> String,
) -> Option<Option<Value>> {
    if ours.is_none() && theirs.is_none() {
        return Some(None);
    }
    let Some(b_list) = extract_string_list(base, normalize) else {
        return resolve_3way_value(base, ours, theirs);
    };
    let Some(o_list) = extract_string_list(ours, normalize) else {
        return resolve_3way_value(base, ours, theirs);
    };
    let Some(t_list) = extract_string_list(theirs, normalize) else {
        return resolve_3way_value(base, ours, theirs);
    };

    let merged = merge_string_lists_3way(&b_list, &o_list, &t_list);
    if merged.is_empty() && ours.is_none() && theirs.is_none() {
        return Some(None);
    }
    Some(Some(Value::Sequence(
        merged.into_iter().map(Value::String).collect(),
    )))
}

fn try_resolve_any_string_list(
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
    normalize: fn(&str) -> String,
) -> Option<Option<Value>> {
    let has_seq =
        matches!(ours, Some(Value::Sequence(_))) || matches!(theirs, Some(Value::Sequence(_)));
    if !has_seq {
        return None;
    }
    let b_list = extract_string_list(base, normalize)?;
    let o_list = extract_string_list(ours, normalize)?;
    let t_list = extract_string_list(theirs, normalize)?;
    let merged = merge_string_lists_3way(&b_list, &o_list, &t_list);
    Some(Some(Value::Sequence(
        merged.into_iter().map(Value::String).collect(),
    )))
}

/// 3-way set merge preserving order (`ours` first, then additions from `theirs`),
/// honoring deletions relative to `base`.
fn merge_string_lists_3way(base: &[String], ours: &[String], theirs: &[String]) -> Vec<String> {
    let base_set: HashSet<&str> = base.iter().map(String::as_str).collect();
    let theirs_set: HashSet<&str> = theirs.iter().map(String::as_str).collect();

    let mut result = Vec::new();
    let mut seen = HashSet::new();

    for item in ours {
        let in_base = base_set.contains(item.as_str());
        let in_theirs = theirs_set.contains(item.as_str());
        // Keep if newly added by ours, or present in base and not deleted by theirs
        if (!in_base || in_theirs) && seen.insert(item.clone()) {
            result.push(item.clone());
        }
    }

    for item in theirs {
        let in_base = base_set.contains(item.as_str());
        // Only add items from theirs that were not in base (deletions from base on ours stay deleted)
        if !in_base && seen.insert(item.clone()) {
            result.push(item.clone());
        }
    }

    result
}

pub(crate) fn format_frontmatter_yaml(map: &Mapping) -> String {
    let mut out = String::new();
    for (k, v) in map {
        let key_str = k.as_str().unwrap_or("");
        match v {
            Value::Sequence(seq) => {
                if seq.is_empty() {
                    out.push_str(&format!("{key_str}: []\n"));
                } else {
                    out.push_str(&format!("{key_str}:\n"));
                    for item in seq {
                        if let Some(s) = item.as_str() {
                            out.push_str(&format!("  - {}\n", format_scalar_str("", s)));
                        } else {
                            let rendered = serde_yaml::to_string(item)
                                .unwrap_or_default()
                                .trim()
                                .to_string();
                            out.push_str(&format!("  - {rendered}\n"));
                        }
                    }
                }
            }
            Value::String(s) => {
                out.push_str(&format!("{key_str}: {}\n", format_scalar_str(key_str, s)));
            }
            Value::Bool(b) => out.push_str(&format!("{key_str}: {b}\n")),
            Value::Number(n) => out.push_str(&format!("{key_str}: {n}\n")),
            Value::Null => out.push_str(&format!("{key_str}: null\n")),
            other => {
                let mut tmp = Mapping::new();
                tmp.insert(k.clone(), other.clone());
                let rendered = serde_yaml::to_string(&tmp).unwrap_or_default();
                let cleaned = rendered.strip_prefix("---\n").unwrap_or(&rendered);
                out.push_str(cleaned);
                if !cleaned.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn format_scalar_str(key: &str, s: &str) -> String {
    let force_quote = matches!(
        key,
        "doctrack_version" | "last_updated" | "initialized" | "date"
    ) || is_iso_date(s)
        || parse_semver_tuple(s).is_some()
        || needs_yaml_quotes(s);

    if force_quote {
        let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        s.to_string()
    }
}

fn needs_yaml_quotes(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    if s.starts_with(' ') || s.ends_with(' ') {
        return true;
    }
    if matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    ) {
        return true;
    }
    if s.parse::<f64>().is_ok() {
        return true;
    }
    if s.starts_with([
        '-', '?', ':', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`',
    ]) {
        return true;
    }
    s.contains(": ") || s.contains(" #") || s.contains('\n') || s.contains('\r')
}

// ---------------------------------------------------------------------------
// Body merge
// ---------------------------------------------------------------------------

fn lines_of(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

fn join_lines(lines: &[String], trailing_newline: bool) -> String {
    let mut out = lines.join("\n");
    if trailing_newline && !lines.is_empty() {
        out.push('\n');
    }
    out
}

/// Takes `&String` to fit `diff3`'s item type.
#[allow(clippy::ptr_arg)]
fn is_blank(l: &String) -> bool {
    l.trim().is_empty()
}

/// A body split at its ATX headings. The first entry holds the lines before
/// the first heading and has no heading.
struct Section {
    /// `level|text|occurrence`, so two headings with the same text stay apart.
    key: String,
    /// Heading text for conflict part names. Empty for the preamble.
    title: String,
    /// All lines, the heading line first.
    lines: Vec<String>,
}

fn heading_of(line: &str) -> Option<(usize, String)> {
    let level = line.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&level) || !line[level..].starts_with(' ') {
        return None;
    }
    Some((
        level,
        line[level..]
            .trim()
            .trim_end_matches('#')
            .trim()
            .to_string(),
    ))
}

fn split_sections(body: &str) -> Vec<Section> {
    let mut sections = vec![Section {
        key: "preamble".to_string(),
        title: String::new(),
        lines: Vec::new(),
    }];
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut in_fence = false;
    for line in body.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
        }
        if !in_fence && let Some((level, title)) = heading_of(line) {
            let base_key = format!("{level}|{title}");
            let n = seen.entry(base_key.clone()).or_insert(0);
            *n += 1;
            sections.push(Section {
                key: format!("{base_key}|{n}"),
                title,
                lines: vec![line.to_string()],
            });
            continue;
        }
        sections
            .last_mut()
            .expect("preamble")
            .lines
            .push(line.to_string());
    }
    sections
}

fn section_part(s: &Section) -> String {
    if s.key == "preamble" {
        "preamble".to_string()
    } else {
        format!("section:{}", s.title)
    }
}

/// Merge two bodies section by section.
fn merge_body(base: Option<&str>, ours: &str, theirs: &str, conflicts: &mut Conflicts) -> String {
    if ours == theirs || base == Some(theirs) {
        return ours.to_string();
    }
    if base == Some(ours) {
        return theirs.to_string();
    }
    let trailing = ours.ends_with('\n') || (ours.is_empty() && theirs.ends_with('\n'));
    let b_secs = base.map(split_sections).unwrap_or_default();
    let o_secs = split_sections(ours);
    let t_secs = split_sections(theirs);
    let find = |secs: &[Section], key: &str| secs.iter().position(|s| s.key == key);

    // Ours order, with sections only theirs has placed after the section
    // that precedes them on their side.
    let mut order: Vec<String> = o_secs.iter().map(|s| s.key.clone()).collect();
    for (i, s) in t_secs.iter().enumerate() {
        if order.contains(&s.key) {
            continue;
        }
        let after = t_secs[..i]
            .iter()
            .rev()
            .find_map(|p| order.iter().position(|k| *k == p.key));
        match after {
            Some(pos) => order.insert(pos + 1, s.key.clone()),
            None => order.push(s.key.clone()),
        }
    }

    let mut out: Vec<String> = Vec::new();
    for key in &order {
        let b = find(&b_secs, key).map(|i| &b_secs[i]);
        let o = find(&o_secs, key).map(|i| &o_secs[i]);
        let t = find(&t_secs, key).map(|i| &t_secs[i]);
        match (b, o, t) {
            (_, Some(o), Some(t)) => out.extend(merge_section(b, o, t, conflicts)),
            (None, Some(o), None) => out.extend(o.lines.iter().cloned()),
            (None, None, Some(t)) => out.extend(t.lines.iter().cloned()),
            (Some(b), Some(kept), None) | (Some(b), None, Some(kept)) => {
                if kept.lines == b.lines {
                    // Removed on one side and untouched on the other.
                    continue;
                }
                let kept_is_ours = o.is_some();
                let body = section_text(kept);
                let (ours_text, theirs_text) = if kept_is_ours {
                    (body, String::new())
                } else {
                    (String::new(), body)
                };
                let block = conflicts.block(
                    &section_part(kept),
                    "modify-delete",
                    "One branch removed this section and the other changed it.",
                    Some(section_text(b)),
                    ours_text,
                    theirs_text,
                );
                out.extend(with_block(kept, &block));
            }
            (_, None, None) => {}
        }
    }
    // A block at the end leaves a blank line ours didn't have.
    if !ours.ends_with("\n\n") {
        while out.last().is_some_and(is_blank) {
            out.pop();
        }
    }
    join_lines(&out, trailing)
}

/// Lines after the heading (all lines for the preamble).
fn content_lines(s: &Section) -> &[String] {
    if s.key == "preamble" {
        &s.lines
    } else {
        &s.lines[1..]
    }
}

/// A section's text without its heading and without blank lines at either
/// end, as shown in a conflict block and kept in the ledger.
fn section_text(s: &Section) -> String {
    let lines = content_lines(s);
    let start = lines
        .iter()
        .position(|l| !is_blank(l))
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|l| !is_blank(l))
        .map_or(start, |e| e + 1);
    join_lines(&lines[start..end], true)
}

/// The heading (if any), a blank line, the block, and a blank line.
fn with_block(s: &Section, block: &str) -> Vec<String> {
    let mut out = Vec::new();
    if s.key != "preamble" {
        out.push(s.lines[0].clone());
        out.push(String::new());
    }
    out.extend(block.lines().map(str::to_string));
    out.push(String::new());
    out
}

fn merge_section(
    base: Option<&Section>,
    ours: &Section,
    theirs: &Section,
    conflicts: &mut Conflicts,
) -> Vec<String> {
    let b_lines = base.map(|b| &b.lines);
    if ours.lines == theirs.lines || b_lines == Some(&theirs.lines) {
        return ours.lines.clone();
    }
    if b_lines == Some(&ours.lines) {
        return theirs.lines.clone();
    }
    let part = section_part(ours);
    let Some(base) = base else {
        let block = conflicts.block(
            &part,
            "add-add",
            "Both branches added this part with different text.",
            None,
            section_text(ours),
            section_text(theirs),
        );
        return with_block(ours, &block);
    };

    if let Some(merged) = diff3(&base.lines, &ours.lines, &theirs.lines, is_blank) {
        return merged;
    }
    if let Some(merged) = merge_keyed(base, ours, theirs, conflicts) {
        return merged;
    }
    let block = conflicts.block(
        &part,
        "prose",
        "Both branches rewrote this part in different ways.",
        Some(section_text(base)),
        section_text(ours),
        section_text(theirs),
    );
    with_block(ours, &block)
}

/// Key for a line that can merge as a row: a table row keyed by its first
/// cell, or a top-level bullet keyed by its first code span or wikilink.
fn row_key(line: &str) -> Option<String> {
    let t = line.trim_end();
    if let Some(cells) = t.strip_prefix('|') {
        if t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t')) {
            return None;
        }
        let first = cells.split('|').next().unwrap_or("").trim();
        return (!first.is_empty()).then(|| format!("|{first}"));
    }
    let item = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "))?;
    let code = item
        .split('`')
        .nth(1)
        .filter(|_| item.matches('`').count() >= 2);
    let link = item
        .find("[[")
        .and_then(|i| item[i + 2..].split("]]").next())
        .map(|l| {
            l.split(['|', '#'])
                .next()
                .unwrap_or(l)
                .trim_end_matches('\\')
        });
    let key = match (item.find('`'), item.find("[[")) {
        (Some(c), Some(l)) if l < c => link,
        (Some(_), _) => code,
        (None, Some(_)) => link,
        (None, None) => None,
    }?;
    (!key.trim().is_empty()).then(|| format!("-{}", key.trim()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Row(String),
    Line(String),
}

/// Merge a section whose differing lines are table rows or keyed bullets.
/// Rows merge by key; a row both sides changed keeps ours in place and gets
/// a conflict block at the end of the section.
fn merge_keyed(
    base: &Section,
    ours: &Section,
    theirs: &Section,
    conflicts: &mut Conflicts,
) -> Option<Vec<String>> {
    fn tokenize(lines: &[String]) -> Option<(Vec<Tok>, HashMap<String, String>)> {
        let mut toks = Vec::new();
        let mut rows = HashMap::new();
        for l in lines {
            match row_key(l) {
                Some(k) => {
                    if rows.insert(k.clone(), l.clone()).is_some() {
                        return None; // Keys must be unique to merge by key.
                    }
                    toks.push(Tok::Row(k));
                }
                None => toks.push(Tok::Line(l.clone())),
            }
        }
        Some((toks, rows))
    }
    let (bt, br) = tokenize(&base.lines)?;
    let (ot, or) = tokenize(&ours.lines)?;
    let (tt, tr) = tokenize(&theirs.lines)?;
    if br.is_empty() && or.is_empty() && tr.is_empty() {
        return None;
    }
    let skeleton = diff3(
        &bt,
        &ot,
        &tt,
        |t| matches!(t, Tok::Line(l) if l.trim().is_empty()),
    )?;

    let mut out = Vec::new();
    let mut row_blocks = Vec::new();
    let mut emitted = HashSet::new();
    for tok in skeleton {
        match tok {
            Tok::Line(l) => out.push(l),
            Tok::Row(k) => {
                if !emitted.insert(k.clone()) {
                    continue;
                }
                let (b, o, t) = (br.get(&k), or.get(&k), tr.get(&k));
                let line = match (o, t) {
                    (Some(o), Some(t)) if o == t || b == Some(t) => o.clone(),
                    (Some(o), Some(t)) if b == Some(o) => t.clone(),
                    (Some(o), Some(t)) => {
                        let label = k[1..].trim_matches('`').to_string();
                        row_blocks.push(conflicts.block(
                            &format!("row:{}:{label}", ours.title),
                            "row",
                            "Both branches changed this row. Rebuild the columns that come from code and keep every fact from both.",
                            b.map(|l| format!("{l}\n")),
                            format!("{o}\n"),
                            format!("{t}\n"),
                        ));
                        o.clone()
                    }
                    (Some(o), None) => o.clone(),
                    (None, Some(t)) => t.clone(),
                    (None, None) => continue,
                };
                out.push(line);
            }
        }
    }
    if !row_blocks.is_empty() {
        let trailing_blank = out.iter().rev().take_while(|l| l.trim().is_empty()).count();
        let tail = out.split_off(out.len() - trailing_blank);
        for block in row_blocks {
            out.push(String::new());
            out.extend(block.lines().map(str::to_string));
        }
        if tail.is_empty() {
            out.push(String::new());
        } else {
            out.extend(tail);
        }
    }
    Some(out)
}

/// Pairs of indices `(i, j)` where `a[i] == b[j]` on a longest common
/// subsequence.
fn lcs_pairs<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// Three-way merge of sequences. Where only one side changed a stretch, it
/// takes that side. Where both sides inserted at the same spot, it keeps
/// both, ours first, and drops their items that ours already inserted there
/// (blank items are never dropped). Returns `None` when both sides changed
/// the same stretch of the base.
fn diff3<T: PartialEq + Clone>(
    base: &[T],
    ours: &[T],
    theirs: &[T],
    blank: impl Fn(&T) -> bool,
) -> Option<Vec<T>> {
    let mo: HashMap<usize, usize> = lcs_pairs(base, ours).into_iter().collect();
    let mt: HashMap<usize, usize> = lcs_pairs(base, theirs).into_iter().collect();
    let mut out = Vec::new();
    let (mut i, mut j, mut k) = (0usize, 0usize, 0usize);
    loop {
        // Next base item matched on both sides, past where we are.
        let stable = (i..base.len()).find_map(|m| match (mo.get(&m), mt.get(&m)) {
            (Some(&oj), Some(&tk)) if oj >= j && tk >= k => Some((m, oj, tk)),
            _ => None,
        });
        let (bm, oj, tk) = stable.unwrap_or((base.len(), ours.len(), theirs.len()));
        let (bc, oc, tc) = (&base[i..bm], &ours[j..oj], &theirs[k..tk]);
        if oc == bc {
            out.extend_from_slice(tc);
        } else if tc == bc || oc == tc {
            out.extend_from_slice(oc);
        } else if bc.is_empty() {
            out.extend_from_slice(oc);
            let extra: Vec<&T> = tc.iter().filter(|x| blank(x) || !oc.contains(x)).collect();
            if extra.iter().any(|x| !blank(x)) {
                out.extend(extra.into_iter().cloned());
            }
        } else {
            return None;
        }
        if stable.is_none() {
            return Some(out);
        }
        out.push(base[bm].clone());
        i = bm + 1;
        j = oj + 1;
        k = tk + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dt_index::conflict::parse_conflict_blocks;
    use dt_index::vault::conflict_marker_lines;

    fn ctx() -> MergeContext {
        MergeContext {
            note: "features/auth.md".to_string(),
            ours: SideInfo::new("main", Some("1111111aaaa")),
            theirs: SideInfo::new("feature", Some("2222222bbbb")),
        }
    }

    /// Oracle that answers from a fixed list of files present after merge.
    struct Present(Vec<&'static str>);
    impl CodeOracle for Present {
        fn exists_after_merge(&self, path: &str) -> Option<bool> {
            Some(self.0.contains(&path))
        }
    }

    fn merge(base: Option<&str>, ours: &str, theirs: &str) -> NoteMerge {
        merge_note(base, ours, theirs, &ctx(), &NoOracle)
    }

    fn assert_clean_note(m: &NoteMerge) {
        assert!(
            conflict_marker_lines(&m.content).is_empty(),
            "markers in:\n{}",
            m.content
        );
        let (fm, _) = split_frontmatter(&m.content).expect("frontmatter");
        assert!(parse_yaml_mapping(fm).is_some(), "bad YAML:\n{fm}");
    }

    const BASE: &str = "---\nfeature: auth\ntype: feature\ndoctrack_version: \"3.0.0\"\nfiles:\n  - src/a.rs\n  - src/b.rs\nlast_updated: \"2026-12-01\"\nsummary: Signs people in.\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Auth\n\n## Overview\n\nBase overview.\n\n## Details\n\nBase details.\n\n- `login` checks the password\n- `logout` clears the session\n\n## Key Symbols\n\n| Symbol | File | Purpose |\n|---|---|---|\n| `login` | src/a.rs | Checks the password |\n| `logout` | src/a.rs | Clears the session |\n";

    #[test]
    fn frontmatter_rules_and_one_sided_sections_merge_cleanly() {
        let ours = BASE
            .replace("3.0.0", "4.0.0")
            .replace("2026-12-01", "2026-12-09")
            .replace("doctrack/audience/claude", "doctrack/audience/agent")
            .replace("  - src/b.rs\n", "  - src/c.rs\n")
            .replace("Base overview.", "Updated overview on main.");
        let theirs = BASE
            .replace("2026-12-01", "2026-12-10")
            .replace("  - src/b.rs\n", "  - src/b.rs\n  - src/d.rs\n")
            .replace("Base details.", "Updated details on feature.");
        let m = merge(Some(BASE), &ours, &theirs);
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        assert_clean_note(&m);
        let c = &m.content;
        assert!(c.contains("doctrack_version: \"4.0.0\""));
        assert!(c.contains("last_updated: \"2026-12-10\""));
        assert!(c.contains("doctrack/audience/agent") && !c.contains("audience/claude"));
        assert!(c.contains("  - src/c.rs\n  - src/d.rs\n") && !c.contains("src/b.rs"));
        assert!(
            c.contains("Updated overview on main.") && c.contains("Updated details on feature.")
        );
    }

    #[test]
    fn lines_both_sides_add_to_one_section_are_all_kept() {
        let ours = BASE.replace(
            "- `logout` clears the session\n",
            "- `logout` clears the session\n- `refresh` renews the token\n",
        );
        let theirs = BASE.replace(
            "- `logout` clears the session\n",
            "- `logout` clears the session\n- `revoke` ends every session\n- `refresh` renews the token\n",
        );
        let m = merge(Some(BASE), &ours, &theirs);
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        let c = &m.content;
        let refresh = c.find("`refresh`").unwrap();
        let revoke = c.find("`revoke`").unwrap();
        assert!(refresh < revoke, "ours first:\n{c}");
        assert_eq!(c.matches("`refresh` renews").count(), 1, "deduped:\n{c}");
    }

    #[test]
    fn rows_merge_by_key_and_a_row_both_changed_gets_a_block() {
        let ours = BASE
            .replace("| Checks the password |", "| Checks the password hash |")
            .replace(
                "| `logout` | src/a.rs | Clears the session |\n",
                "| `logout` | src/a.rs | Clears the session |\n| `refresh` | src/b.rs | Renews the token |\n",
            );
        let theirs = BASE
            .replace("| Checks the password |", "| Verifies credentials |")
            .replace(
                "| `logout` | src/a.rs | Clears the session |\n",
                "| `logout` | src/c.rs | Clears the session |\n| `revoke` | src/b.rs | Ends every session |\n",
            );
        let m = merge(Some(BASE), &ours, &theirs);
        assert_clean_note(&m);
        assert_eq!(m.conflicts.len(), 1, "{:?}", m.conflicts);
        let conflict = &m.conflicts[0];
        assert_eq!(conflict.part, "row:Key Symbols:login");
        assert_eq!(conflict.rule, "row");
        let c = &m.content;
        assert!(c.contains("| `login` | src/a.rs | Checks the password hash |"));
        assert!(c.contains("| `logout` | src/c.rs | Clears the session |"));
        assert!(c.contains("| `refresh` |") && c.contains("| `revoke` |"));
        let blocks = parse_conflict_blocks(c);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].theirs_text.contains("Verifies credentials"));
    }

    #[test]
    fn prose_both_rewrote_becomes_a_block_with_both_sides() {
        let ours = BASE.replace("Base overview.", "Ours overview.");
        let theirs = BASE.replace("Base overview.", "Theirs overview.");
        let m = merge(Some(BASE), &ours, &theirs);
        assert_clean_note(&m);
        assert_eq!(m.conflicts.len(), 1);
        let conflict = &m.conflicts[0];
        assert_eq!(conflict.part, "section:Overview");
        assert_eq!(conflict.rule, "prose");
        assert_eq!(conflict.base.as_deref(), Some("Base overview.\n"));
        let blocks = parse_conflict_blocks(&m.content);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].id, conflict.id);
        assert!(blocks[0].ours_text.contains("Ours overview."));
        assert!(blocks[0].theirs_text.contains("Theirs overview."));
        assert_eq!(blocks[0].ours_label, "main @ 1111111");
        // The heading stays outside the block, and the rest of the note is intact.
        assert!(m.content.contains("## Overview\n\n<!-- doctrack:conflict"));
        assert!(m.content.contains("Base details."));
    }

    #[test]
    fn a_field_both_changed_keeps_ours_and_parses() {
        let ours = BASE.replace("Signs people in.", "Signs people in with a password.");
        let theirs = BASE.replace("Signs people in.", "Signs people in with a passkey.");
        let m = merge(Some(BASE), &ours, &theirs);
        assert_clean_note(&m);
        assert_eq!(m.conflicts.len(), 1);
        assert_eq!(m.conflicts[0].part, "field:summary");
        assert!(
            m.content
                .contains("summary: Signs people in with a password.\n")
        );
        let (_, body) = split_frontmatter(&m.content).unwrap();
        assert!(body.starts_with("<!-- doctrack:conflict"), "{body}");
        let blocks = parse_conflict_blocks(&m.content);
        assert_eq!(
            blocks[0].theirs_text,
            "summary: Signs people in with a passkey.\n"
        );
    }

    #[test]
    fn status_takes_the_more_cautious_or_what_the_code_shows() {
        let ours = BASE.replace("doctrack/status/active", "doctrack/status/deprecated");
        let theirs = BASE.replace("doctrack/status/active", "doctrack/status/draft");
        let m = merge(Some(BASE), &ours, &theirs);
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        assert!(m.content.contains("doctrack/status/deprecated"));
        assert!(!m.content.contains("doctrack/status/draft"));
        assert!(m.decisions[0].contains("more cautious"));

        // Files gone at the merged commit: the code settles it.
        let gone = merge_note(Some(BASE), &ours, &theirs, &ctx(), &Present(vec![]));
        assert!(gone.decisions[0].contains("none of the note's files exist"));
        assert!(gone.content.contains("doctrack/status/deprecated"));

        // Two retired statuses: no rule picks, so both are kept.
        let theirs = BASE.replace("doctrack/status/active", "doctrack/status/superseded");
        let tie = merge(Some(BASE), &ours, &theirs);
        assert_eq!(tie.conflicts.len(), 1);
        assert_eq!(tie.conflicts[0].part, "field:status");
        assert_eq!(tie.content.matches("doctrack/status/").count(), 1);
        let b = &parse_conflict_blocks(&tie.content)[0];
        assert_eq!(b.theirs_text, "status: superseded\n");
    }

    #[test]
    fn generated_notes_keep_ours_and_ask_for_a_rebuild() {
        let gen_base = BASE.replace(
            "summary: Signs people in.\n",
            "summary: Signs people in.\ngenerated: true\ngenerated_hash: sha256:base\n",
        );
        let ours = gen_base
            .replace("Base overview.", "Ours regenerated.")
            .replace("sha256:base", "sha256:ours");
        let theirs = gen_base
            .replace("Base details.", "Theirs regenerated.")
            .replace("sha256:base", "sha256:theirs");
        let m = merge(Some(&gen_base), &ours, &theirs);
        assert_eq!(m.conflicts.len(), 1);
        assert_eq!(m.conflicts[0].rule, "generated");
        assert!(!m.conflicts[0].has_block);
        assert!(
            m.content.contains("Ours regenerated.") && !m.content.contains("Theirs regenerated.")
        );
        assert!(m.content.contains("generated_hash: sha256:ours"));
        assert!(parse_conflict_blocks(&m.content).is_empty());

        // Only one side changed the body: take it with its hash.
        let one = merge(
            Some(&gen_base),
            &gen_base.replace("sha256:base", "sha256:x"),
            &theirs,
        );
        assert!(one.conflicts.is_empty());
        assert!(
            one.content.contains("Theirs regenerated.") && one.content.contains("sha256:theirs")
        );
    }

    #[test]
    fn both_sides_adding_the_same_note_keeps_shared_parts_and_blocks_the_rest() {
        let ours = "---\ntype: feature\ntags:\n  - doctrack/type/feature\n---\n# Billing\n\n## Overview\n\nOurs overview.\n\n## Files\n\n- `src/pay.rs`\n";
        let theirs = "---\ntype: feature\ntags:\n  - doctrack/type/feature\n  - doctrack/package/core\n---\n# Billing\n\n## Overview\n\nTheirs overview.\n\n## Files\n\n- `src/pay.rs`\n";
        let m = merge(None, ours, theirs);
        assert_clean_note(&m);
        assert_eq!(m.conflicts.len(), 1, "{:?}", m.conflicts);
        assert_eq!(m.conflicts[0].rule, "add-add");
        assert!(m.content.contains("doctrack/package/core"));
        assert_eq!(m.content.matches("`src/pay.rs`").count(), 1);
    }

    #[test]
    fn a_section_removed_on_one_side_and_changed_on_the_other_is_kept() {
        let ours = BASE.replace("## Overview\n\nBase overview.\n\n", "");
        let theirs = BASE.replace("Base overview.", "Theirs overview.");
        let m = merge(Some(BASE), &ours, &theirs);
        assert_clean_note(&m);
        assert_eq!(m.conflicts.len(), 1);
        assert_eq!(m.conflicts[0].rule, "modify-delete");
        let b = &parse_conflict_blocks(&m.content)[0];
        assert_eq!(b.ours_text, "");
        assert!(b.theirs_text.contains("Theirs overview."));

        // Removed on one side, untouched on the other: the removal wins.
        let gone = merge(
            Some(BASE),
            &ours,
            &BASE.replace("Base details.", "New details."),
        );
        assert!(gone.conflicts.is_empty());
        assert!(!gone.content.contains("## Overview"));
    }

    #[test]
    fn malformed_frontmatter_never_writes_markers() {
        let bad = "---\ntitle: [unclosed\n---\n# Note\n\nBase.\n";
        let ours = bad.replace("Base.", "Ours.");
        let theirs = bad.replace("Base.", "Theirs.");
        let m = merge(Some(bad), &ours, &theirs);
        assert!(conflict_marker_lines(&m.content).is_empty());
        assert_eq!(m.conflicts[0].rule, "malformed-frontmatter");
        let b = &parse_conflict_blocks(&m.content)[0];
        assert!(b.theirs_text.contains("Theirs."));

        // Changes in different places still merge as text.
        let ours = format!("{bad}\nOurs tail.\n");
        let theirs = bad.replace("# Note", "# Note title");
        let m = merge(Some(bad), &ours, &theirs);
        assert!(m.conflicts.is_empty());
        assert!(m.content.contains("# Note title") && m.content.contains("Ours tail."));
    }

    #[test]
    fn every_merge_keeps_every_added_fact() {
        let ours = BASE
            .replace("Base overview.", "Ours overview with [[sessions]].")
            .replace("  - src/b.rs\n", "  - src/b.rs\n  - src/o.rs\n");
        let theirs = BASE
            .replace("Base overview.", "Theirs overview with `token_store`.")
            .replace(
                "## Key Symbols",
                "## Notes\n\nTheirs note.\n\n## Key Symbols",
            );
        let m = merge(Some(BASE), &ours, &theirs);
        let missing = dt_index::facts::missing_facts(Some(BASE), &ours, &theirs, &m.content, &[]);
        assert!(missing.is_empty(), "{missing:?}\n{}", m.content);
    }

    #[test]
    fn diff3_unions_inserts_and_refuses_overlapping_edits() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let base = s(&["a", "b", "c"]);
        assert_eq!(
            diff3(
                &base,
                &s(&["a", "x", "b", "c"]),
                &s(&["a", "y", "b", "c"]),
                is_blank
            ),
            Some(s(&["a", "x", "y", "b", "c"]))
        );
        assert_eq!(
            diff3(&base, &s(&["a", "c"]), &s(&["a", "b", "c", "d"]), is_blank),
            Some(s(&["a", "c", "d"]))
        );
        assert_eq!(
            diff3(&base, &s(&["a", "B", "c"]), &s(&["a", "b2", "c"]), is_blank),
            None
        );
    }
}
