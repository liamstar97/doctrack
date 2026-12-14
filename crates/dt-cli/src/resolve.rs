//! `doctrack resolve --list | --apply | --defer | --flag | --auto`.
//!
//! The merge driver leaves a conflict block in a note, and an entry in
//! `.doctrack/.conflicts/`, for each part it can't settle. This module is the
//! queue agents work through:
//!
//! - `--list` shows every open conflict with the base, both sides, the code
//!   they refer to, how old it is and whether it needs a person.
//! - `--apply <id>` writes a choice into the note. It runs the coverage check
//!   first and refuses a choice that drops a fact from either side unless the
//!   fact is named with `--drop` and a `--reason`.
//! - `--defer <id>` keeps it open with a short note.
//! - `--flag <id>` marks it as a judgment call: the note gets the
//!   `doctrack/status/conflicted` tag until the last flag on it is settled.
//! - `--auto` (also run by `doctrack refresh`) settles a conflict when the
//!   code now matches one side exactly: a path or symbol named only by that
//!   side exists, and those named only by the other side don't.
//!
//! A conflict open for [`ESCALATE_DAYS`] days or after [`ESCALATE_ATTEMPTS`]
//! attempts needs a decision from a person. `validate` and `refresh` report
//! it. doctrack notifies no one.
//!
//! Set `DOCTRACK_NOW` to an RFC 3339 time to fix the clock, as the tests do.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_yaml::{Mapping, Value};

use dt_index::Index;
use dt_index::conflict::{
    self, ConflictBlock, ConflictSide, Deferral, LEDGER_SCHEMA, LedgerEntry, ledger_dir,
    read_ledger, write_ledger_entry,
};
use dt_index::facts::{missing_facts, note_facts};

use crate::merge_driver::{
    format_frontmatter_yaml, parse_yaml_mapping, set_status, split_frontmatter,
};

/// A conflict open this many days needs a decision from a person.
pub const ESCALATE_DAYS: i64 = 14;
/// A conflict with this many failed or deferred attempts needs a person.
pub const ESCALATE_ATTEMPTS: u32 = 3;
/// Tag a flagged note carries until its last flag is settled.
pub const CONFLICTED_TAG: &str = "doctrack/status/conflicted";
/// Version of the `resolve --list --json` output.
pub const QUEUE_SCHEMA: u32 = 1;

/// The current time, or `DOCTRACK_NOW` when set.
pub fn now() -> DateTime<Utc> {
    std::env::var("DOCTRACK_NOW")
        .ok()
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_else(Utc::now)
}

/// Whole days since the entry was created, or 0 when its date doesn't parse.
pub fn age_days(entry: &LedgerEntry, now: DateTime<Utc>) -> i64 {
    DateTime::parse_from_rfc3339(&entry.created)
        .map(|c| (now - c.with_timezone(&Utc)).num_days().max(0))
        .unwrap_or(0)
}

/// True when the conflict has waited long enough, or failed often enough,
/// that a person should decide it.
pub fn needs_decision(entry: &LedgerEntry, now: DateTime<Utc>) -> bool {
    age_days(entry, now) >= ESCALATE_DAYS || entry.attempts >= ESCALATE_ATTEMPTS
}

// ---------------------------------------------------------------------------
// Loading the queue
// ---------------------------------------------------------------------------

/// One open conflict: its ledger entry and, unless it is ledger-only, the
/// block in the note.
#[derive(Debug, Clone)]
struct Open {
    entry: LedgerEntry,
    /// Absolute path of the note.
    note_path: PathBuf,
    block: Option<ConflictBlock>,
    /// The ledger entry was missing and has been rebuilt from the block.
    rebuilt: bool,
}

#[derive(Debug, Default)]
struct Loaded {
    open: Vec<Open>,
    /// Entries whose block was removed by hand. `sync` deletes them.
    closed_by_hand: Vec<LedgerEntry>,
    ledger_errors: Vec<String>,
}

fn vault_rel(vault_root: &Path, path: &Path) -> String {
    path.strip_prefix(vault_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Read every block in the vault and every ledger entry, and pair them up.
/// A block without an entry gets one rebuilt from the block. An entry whose
/// block is gone was settled by hand. With `sync`, both fixes are written.
fn load(root: &Path, sync: bool) -> Result<Loaded> {
    let vault_root = dt_index::vault_location::vault_root(root);
    let index = Index::new(root.to_path_buf(), vault_root.clone());
    index.build_vault_only()?;
    let mut blocks: BTreeMap<String, (PathBuf, ConflictBlock)> = BTreeMap::new();
    for note in index.vault_notes.iter() {
        for block in &note.conflict_blocks {
            blocks
                .entry(block.id.clone())
                .or_insert_with(|| (note.path.clone(), block.clone()));
        }
    }

    let mut out = Loaded::default();
    let mut seen = BTreeSet::new();
    for (path, parsed) in read_ledger(&vault_root) {
        let mut entry = match parsed {
            Ok(e) => e,
            Err(e) => {
                out.ledger_errors
                    .push(format!("{}: {e:#}", vault_rel(&vault_root, &path)));
                continue;
            }
        };
        seen.insert(entry.id.clone());
        if let Some((note_path, block)) = blocks.get(&entry.id) {
            // The note may have moved since the merge.
            let rel = vault_rel(&vault_root, note_path);
            if entry.note != rel {
                entry.note = rel;
                if sync {
                    write_ledger_entry(&vault_root, &entry)?;
                }
            }
            out.open.push(Open {
                entry,
                note_path: note_path.clone(),
                block: Some(block.clone()),
                rebuilt: false,
            });
        } else if is_ledger_only(&entry) {
            let note_path = vault_root.join(&entry.note);
            out.open.push(Open {
                entry,
                note_path,
                block: None,
                rebuilt: false,
            });
        } else {
            if sync {
                fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
            }
            out.closed_by_hand.push(entry);
        }
    }

    for (id, (note_path, block)) in blocks {
        if seen.contains(&id) {
            continue;
        }
        let entry = entry_from_block(&vault_rel(&vault_root, &note_path), &block);
        if sync {
            write_ledger_entry(&vault_root, &entry)?;
        }
        out.open.push(Open {
            entry,
            note_path,
            block: Some(block),
            rebuilt: true,
        });
    }
    out.open
        .sort_by(|a, b| (&a.entry.note, &a.entry.id).cmp(&(&b.entry.note, &b.entry.id)));
    Ok(out)
}

/// Entries the merge driver writes without a block in the note.
fn is_ledger_only(entry: &LedgerEntry) -> bool {
    entry.rule == "generated"
}

/// Labels in a block read `main @ 1a2b3c4`. Split them back apart.
fn side_from_label(label: &str, text: &str) -> ConflictSide {
    let (label, commit) = match label.split_once(" @ ") {
        Some((l, c)) => (l.to_string(), Some(c.to_string())),
        None => (label.to_string(), None),
    };
    ConflictSide {
        label,
        commit,
        text: text.to_string(),
    }
}

fn entry_from_block(note: &str, block: &ConflictBlock) -> LedgerEntry {
    LedgerEntry {
        schema: LEDGER_SCHEMA,
        id: block.id.clone(),
        note: note.to_string(),
        part: block.part.clone(),
        rule: "rebuilt".to_string(),
        created: now().to_rfc3339(),
        base: None,
        ours: side_from_label(&block.ours_label, &block.ours_text),
        theirs: side_from_label(&block.theirs_label, &block.theirs_text),
        status: "open".to_string(),
        attempts: 0,
        deferrals: Vec::new(),
        reason: "The ledger entry was missing, so doctrack rebuilt it from the block in the note. The base is unknown.".to_string(),
    }
}

/// Vault notes git left unmerged: modify/delete and rename/rename, where git
/// doesn't call the merge driver.
fn tree_conflicts(root: &Path) -> Vec<String> {
    let Ok(out) = Command::new("git")
        .args(["ls-files", "-u", "--", ".doctrack"])
        .current_dir(root)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let mut paths: BTreeSet<String> = BTreeSet::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some((_, path)) = line.split_once('\t') {
            paths.insert(path.to_string());
        }
    }
    paths.into_iter().collect()
}

// ---------------------------------------------------------------------------
// --list
// ---------------------------------------------------------------------------

/// A place in a file, 1-based and inclusive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Location {
    /// Path relative to the project root.
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
}

impl Location {
    /// `path:line`, the form editors and terminals open.
    pub fn link(&self) -> String {
        format!("{}:{}", self.path, self.start_line)
    }
}

/// Code that one or both sides refer to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CodeRef {
    /// The code span as written in the note.
    pub name: String,
    /// `ours`, `theirs` or `both`.
    pub side: String,
    #[serde(flatten)]
    pub location: Location,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueSide {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub text: String,
}

impl From<&ConflictSide> for QueueSide {
    fn from(s: &ConflictSide) -> Self {
        Self {
            label: s.label.clone(),
            commit: s.commit.clone(),
            text: s.text.clone(),
        }
    }
}

/// One open conflict as `resolve --list --json` shows it.
#[derive(Debug, Clone, Serialize)]
pub struct QueueItem {
    pub id: String,
    /// Note path relative to the vault.
    pub note: String,
    pub part: String,
    pub part_title: String,
    pub rule: String,
    pub reason: String,
    /// `open` or `flagged`.
    pub status: String,
    pub created: String,
    pub age_days: i64,
    pub attempts: u32,
    pub needs_decision: bool,
    /// Where the block sits in the note. `None` for a generated note, which
    /// has no block.
    pub block: Option<Location>,
    pub base: Option<String>,
    pub ours: QueueSide,
    pub theirs: QueueSide,
    pub code: Vec<CodeRef>,
    pub deferrals: Vec<Deferral>,
    /// The ledger entry was missing and has been rebuilt from the block.
    pub rebuilt: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueReport {
    pub schema: u32,
    pub vault_exists: bool,
    pub conflicts: Vec<QueueItem>,
    /// Vault notes git left unmerged, such as modify/delete.
    pub tree_conflicts: Vec<String>,
    /// Ledger entries removed because their block was already gone.
    pub closed_by_hand: Vec<String>,
    pub ledger_errors: Vec<String>,
}

/// `doctrack resolve --list`. Also rebuilds missing ledger entries and
/// removes entries whose block was settled by hand.
pub fn list(root: &Path) -> Result<QueueReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(QueueReport {
            schema: QUEUE_SCHEMA,
            vault_exists: false,
            conflicts: Vec::new(),
            tree_conflicts: Vec::new(),
            closed_by_hand: Vec::new(),
            ledger_errors: Vec::new(),
        });
    }
    let loaded = load(root, true)?;
    let index = Index::new(root.to_path_buf(), vault_root.clone());
    if !loaded.open.is_empty() {
        index.build()?;
    }
    let now = now();
    let conflicts = loaded
        .open
        .iter()
        .map(|o| queue_item(root, &index, o, now))
        .collect();
    Ok(QueueReport {
        schema: QUEUE_SCHEMA,
        vault_exists: true,
        conflicts,
        tree_conflicts: tree_conflicts(root),
        closed_by_hand: loaded
            .closed_by_hand
            .iter()
            .map(|e| format!("{} in {}", e.id, e.note))
            .collect(),
        ledger_errors: loaded.ledger_errors,
    })
}

fn queue_item(root: &Path, index: &Index, o: &Open, now: DateTime<Utc>) -> QueueItem {
    let e = &o.entry;
    let note_rel_root = format!(".doctrack/{}", e.note);
    let mut code = code_refs(root, index, &e.ours.text, &e.theirs.text);
    if code.is_empty() {
        code = note_files(root, &o.note_path);
    }
    QueueItem {
        id: e.id.clone(),
        note: e.note.clone(),
        part: e.part.clone(),
        part_title: conflict::part_title(&e.part),
        rule: e.rule.clone(),
        reason: e.reason.clone(),
        status: e.status.clone(),
        created: e.created.clone(),
        age_days: age_days(e, now),
        attempts: e.attempts,
        needs_decision: needs_decision(e, now),
        block: o.block.as_ref().map(|b| Location {
            path: note_rel_root.clone(),
            start_line: b.start_line,
            end_line: b.end_line,
        }),
        base: e.base.clone(),
        ours: (&e.ours).into(),
        theirs: (&e.theirs).into(),
        code,
        deferrals: e.deferrals.clone(),
        rebuilt: o.rebuilt,
    }
}

/// Code spans in a side's text, as written.
fn code_spans(text: &str) -> BTreeSet<String> {
    note_facts(text)
        .into_iter()
        .filter_map(|f| f.strip_prefix("code:").map(str::to_string))
        .collect()
}

fn looks_like_path(span: &str) -> bool {
    !span.contains(' ')
        && (span.contains('/')
            || Path::new(span).extension().is_some_and(|x| {
                x.len() <= 5
                    && x.to_string_lossy()
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric())
            }))
}

/// The name a symbol span refers to: `Index::build()` is `build`.
fn symbol_name(span: &str) -> Option<&str> {
    let s = span.trim_end_matches("()");
    let last = s.rsplit([':', '.']).next().unwrap_or(s);
    let valid = !last.is_empty()
        && last
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
        && last.chars().all(|c| c.is_alphanumeric() || c == '_');
    valid.then_some(last)
}

/// A span that reads as code rather than as a plain word like `true`: it
/// names a path, has a separator or call parens, or mixes case or
/// underscores inside the word.
fn looks_like_code(span: &str) -> bool {
    if looks_like_path(span) {
        return true;
    }
    if span.contains(' ') || symbol_name(span).is_none() {
        return false;
    }
    span.contains("::")
        || span.contains('.')
        || span.ends_with("()")
        || span.contains('_')
        || span.chars().skip(1).any(|c| c.is_uppercase())
}

fn file_location(root: &Path, rel: &str) -> Option<Location> {
    let abs = root.join(rel);
    if !abs.is_file() {
        return None;
    }
    let lines = fs::read_to_string(&abs)
        .map(|s| s.lines().count().max(1))
        .unwrap_or(1);
    Some(Location {
        path: rel.to_string(),
        start_line: 1,
        end_line: lines,
    })
}

fn symbol_locations(root: &Path, index: &Index, span: &str) -> Vec<Location> {
    let Some(name) = symbol_name(span) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for id in index.definitions_of(name) {
        if let Some(symbols) = index.code_symbols.get(&id.file) {
            for sym in symbols.iter().filter(|s| s.name == name) {
                out.push(Location {
                    path: id
                        .file
                        .strip_prefix(root)
                        .unwrap_or(&id.file)
                        .to_string_lossy()
                        .replace('\\', "/"),
                    start_line: sym.start_line as usize + 1,
                    end_line: sym.end_line as usize + 1,
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.path, a.start_line).cmp(&(&b.path, b.start_line)));
    out.dedup();
    out
}

/// Where a span points in the code now, if anywhere.
fn locate(root: &Path, index: &Index, span: &str) -> Vec<Location> {
    if looks_like_path(span)
        && let Some(loc) = file_location(root, span)
    {
        return vec![loc];
    }
    symbol_locations(root, index, span)
}

fn code_refs(root: &Path, index: &Index, ours: &str, theirs: &str) -> Vec<CodeRef> {
    let o = code_spans(ours);
    let t = code_spans(theirs);
    let mut out = Vec::new();
    for span in o.union(&t) {
        let side = match (o.contains(span), t.contains(span)) {
            (true, true) => "both",
            (true, false) => "ours",
            _ => "theirs",
        };
        for location in locate(root, index, span) {
            out.push(CodeRef {
                name: span.clone(),
                side: side.to_string(),
                location,
            });
        }
    }
    out
}

/// When neither side names code, fall back to the files the note covers.
fn note_files(root: &Path, note_path: &Path) -> Vec<CodeRef> {
    let Ok(content) = fs::read_to_string(note_path) else {
        return Vec::new();
    };
    let Some(map) = split_frontmatter(&content).and_then(|(raw, _)| parse_yaml_mapping(raw)) else {
        return Vec::new();
    };
    let Some(Value::Sequence(files)) = map.get(Value::String("files".to_string())) else {
        return Vec::new();
    };
    files
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|f| {
            file_location(root, f).map(|location| CodeRef {
                name: f.to_string(),
                side: "note".to_string(),
                location,
            })
        })
        .collect()
}

pub fn format_queue(r: &QueueReport) -> String {
    if !r.vault_exists {
        return "No .doctrack/ vault found in this directory.".to_string();
    }
    let mut out = String::new();
    if r.conflicts.is_empty() && r.tree_conflicts.is_empty() {
        out.push_str("No open conflicts in the vault.\n");
    }
    if !r.conflicts.is_empty() {
        out.push_str(&format!("{} open conflict(s):\n\n", r.conflicts.len()));
    }
    for (i, c) in r.conflicts.iter().enumerate() {
        let place = c
            .block
            .as_ref()
            .map(Location::link)
            .unwrap_or_else(|| format!(".doctrack/{}", c.note));
        let mut tags = Vec::new();
        if c.status == "flagged" {
            tags.push("flagged".to_string());
        }
        if c.needs_decision {
            tags.push("needs a decision".to_string());
        }
        let tags = if tags.is_empty() {
            String::new()
        } else {
            format!(" [{}]", tags.join(", "))
        };
        out.push_str(&format!(
            "{}. {} {} at {}{tags}\n   {}\n   Open {} day(s), {} attempt(s). Ours: {}. Theirs: {}.\n",
            i + 1,
            c.id,
            c.part_title,
            place,
            c.reason,
            c.age_days,
            c.attempts,
            side_label(&c.ours),
            side_label(&c.theirs),
        ));
        for code in &c.code {
            out.push_str(&format!(
                "   Code ({}): `{}` at {}\n",
                code.side,
                code.name,
                code.location.link()
            ));
        }
        for d in &c.deferrals {
            out.push_str(&format!("   Deferred {}: {}\n", d.date, d.note));
        }
        out.push('\n');
    }
    if !r.tree_conflicts.is_empty() {
        out.push_str(
            "Git left these notes unmerged (modify/delete or rename/rename). Keep the version that matches the code, then `git add` it:\n",
        );
        for p in &r.tree_conflicts {
            out.push_str(&format!("- {p}\n"));
        }
        out.push('\n');
    }
    for c in &r.closed_by_hand {
        out.push_str(&format!(
            "Removed the ledger entry for {c}: its block is gone.\n"
        ));
    }
    for e in &r.ledger_errors {
        out.push_str(&format!("Ledger entry doesn't parse: {e}\n"));
    }
    if !r.conflicts.is_empty() {
        out.push_str(
            "Settle one with `doctrack resolve --apply <id> --take ours|theirs` or `--text <file>`, or `--defer <id> --note <why>`.\n",
        );
    }
    out.trim_end().to_string()
}

fn side_label(s: &QueueSide) -> String {
    match &s.commit {
        Some(c) => format!("{} @ {}", s.label, &c[..c.len().min(7)]),
        None => s.label.clone(),
    }
}

// ---------------------------------------------------------------------------
// --apply
// ---------------------------------------------------------------------------

/// What to put in place of a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    Ours,
    Theirs,
    /// Text written by the agent or the person.
    Text(String),
}

impl Choice {
    fn name(&self) -> &'static str {
        match self {
            Choice::Ours => "ours",
            Choice::Theirs => "theirs",
            Choice::Text(_) => "text",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApplyOptions {
    pub id: String,
    pub choice: Choice,
    /// Facts the choice drops on purpose, as `--list` and refusals print them.
    pub drops: Vec<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    pub id: String,
    pub note: String,
    pub part: String,
    pub choice: String,
    pub applied: bool,
    /// Facts from either side the choice would lose. Non-empty means refused.
    pub missing: Vec<String>,
    pub dropped: Vec<String>,
    pub reason: Option<String>,
    pub attempts: u32,
    /// The note's `doctrack/status/conflicted` tag came off.
    pub cleared_flag: bool,
}

/// `doctrack resolve --apply`. A refusal is an `Ok` report with
/// `applied: false`; the attempt is counted in the ledger.
pub fn apply(root: &Path, opts: &ApplyOptions) -> Result<ApplyReport> {
    if !opts.drops.is_empty() && opts.reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
        bail!("`--drop` needs `--reason` to say why the fact can go");
    }
    let vault_root = dt_index::vault_location::vault_root(root);
    let loaded = load(root, false)?;
    let Some(open) = loaded.open.into_iter().find(|o| o.entry.id == opts.id) else {
        bail!(
            "No open conflict with id `{}`. Run `doctrack resolve --list` to see the queue",
            opts.id
        );
    };
    apply_open(&vault_root, open, opts)
}

fn apply_open(vault_root: &Path, open: Open, opts: &ApplyOptions) -> Result<ApplyReport> {
    let mut entry = open.entry.clone();
    let result = match &opts.choice {
        Choice::Ours => entry.ours.text.clone(),
        Choice::Theirs => entry.theirs.text.clone(),
        Choice::Text(t) => t.clone(),
    };

    let missing: Vec<String> = missing_facts(
        entry.base.as_deref(),
        &entry.ours.text,
        &entry.theirs.text,
        &result,
        &opts.drops,
    );
    let mut report = ApplyReport {
        id: entry.id.clone(),
        note: entry.note.clone(),
        part: entry.part.clone(),
        choice: opts.choice.name().to_string(),
        applied: false,
        missing: missing.clone(),
        dropped: opts.drops.clone(),
        reason: opts.reason.clone(),
        attempts: entry.attempts,
        cleared_flag: false,
    };
    if !missing.is_empty() {
        entry.attempts += 1;
        report.attempts = entry.attempts;
        write_ledger_entry(vault_root, &entry)?;
        return Ok(report);
    }

    let content = fs::read_to_string(&open.note_path)
        .with_context(|| format!("reading {}", open.note_path.display()))?;
    let updated = match &open.block {
        Some(block) => write_choice(&content, block, &entry, &result, &opts.choice)?,
        None => write_ledger_only(&content, &entry, &result, &opts.choice)?,
    };

    // Remove the ledger entry, then the flag if no other flag on the note
    // is still open.
    let ledger_file = ledger_dir(vault_root).join(format!("{}.json", entry.id));
    let still_flagged = read_ledger(vault_root).into_iter().any(|(path, e)| {
        path != ledger_file && e.is_ok_and(|e| e.note == entry.note && e.status == "flagged")
    });
    let (updated, cleared) = if still_flagged {
        (updated, false)
    } else {
        remove_conflicted_tag(&updated)
    };
    fs::write(&open.note_path, &updated)
        .with_context(|| format!("writing {}", open.note_path.display()))?;
    if ledger_file.exists() {
        fs::remove_file(&ledger_file)
            .with_context(|| format!("removing {}", ledger_file.display()))?;
    }
    report.applied = true;
    report.cleared_flag = cleared;
    Ok(report)
}

fn lines_with_end(s: &str) -> Vec<String> {
    s.lines().map(str::to_string).collect()
}

fn join(lines: &[String]) -> String {
    let mut s = lines.join("\n");
    s.push('\n');
    s
}

/// Put the choice where the block was, following how the merge driver laid
/// the part out.
fn write_choice(
    content: &str,
    block: &ConflictBlock,
    entry: &LedgerEntry,
    result: &str,
    choice: &Choice,
) -> Result<String> {
    let part = entry.part.as_str();
    if part == "note" {
        // The block holds both whole files: the choice is the whole note.
        let mut out = result.to_string();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return Ok(out);
    }

    let mut lines = lines_with_end(content);
    let (start, end) = (block.start_line - 1, block.end_line);
    if end > lines.len() || !lines[start].contains(&block.id) {
        bail!(
            "The block for `{}` moved while it was being read. Run the command again",
            block.id
        );
    }
    let new_lines: Vec<String> = result.lines().map(str::to_string).collect();

    if let Some(key) = part.strip_prefix("field:") {
        remove_block_lines(&mut lines, start, end);
        let content = join(&lines);
        return set_field(&content, key, result);
    }
    if part.starts_with("row:") {
        remove_block_lines(&mut lines, start, end);
        let ours_row = entry.ours.text.trim_end();
        let Some(pos) = lines.iter().position(|l| l.trim_end() == ours_row) else {
            // The row we kept is no longer in the table.
            if matches!(choice, Choice::Ours) || new_lines.is_empty() {
                return Ok(join(&lines));
            }
            bail!(
                "Couldn't find the row this conflict kept, so doctrack can't tell where the choice goes. Edit the table, then remove the block and run `doctrack resolve --list`"
            );
        };
        lines.splice(pos..pos + 1, new_lines);
        return Ok(join(&lines));
    }

    // A section, the preamble, or anything else: the block stands in for
    // the part's text.
    if new_lines.is_empty() {
        remove_block_lines(&mut lines, start, end);
        if let Some(title) = part.strip_prefix("section:") {
            remove_empty_heading(&mut lines, start, title);
        }
    } else {
        lines.splice(start..end, new_lines);
    }
    Ok(join(&lines))
}

/// Remove a block and one blank line next to it, so no double gap is left.
fn remove_block_lines(lines: &mut Vec<String>, start: usize, end: usize) {
    lines.drain(start..end);
    let blank_at =
        |i: usize, lines: &Vec<String>| lines.get(i).is_some_and(|l| l.trim().is_empty());
    if blank_at(start, lines) && (start == 0 || blank_at(start - 1, lines)) {
        lines.remove(start);
    } else if start > 0 && blank_at(start - 1, lines) && start == lines.len() {
        lines.remove(start - 1);
    }
}

/// After a section was removed on purpose, drop its heading when nothing
/// is left under it.
fn remove_empty_heading(lines: &mut Vec<String>, at: usize, title: &str) {
    let Some(h) = (0..at).rev().find(|&i| !lines[i].trim().is_empty()) else {
        return;
    };
    let heading = lines[h].trim_start_matches('#').trim();
    if !lines[h].starts_with('#') || heading != title {
        return;
    }
    let next_content = lines[h + 1..]
        .iter()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.starts_with('#'))
        .unwrap_or(true);
    if next_content {
        let mut stop = h + 1;
        while stop < lines.len() && lines[stop].trim().is_empty() {
            stop += 1;
        }
        let keep_blank = h > 0 && stop < lines.len();
        lines.drain(h..stop);
        if keep_blank && h > 0 && !lines[h - 1].trim().is_empty() {
            lines.insert(h, String::new());
        }
    }
}

fn frontmatter_parts(content: &str) -> Result<(Mapping, String)> {
    let Some((raw, body)) = split_frontmatter(content) else {
        bail!("The note has no frontmatter");
    };
    let Some(map) = parse_yaml_mapping(raw) else {
        bail!("The note's frontmatter doesn't parse");
    };
    Ok((map, body.to_string()))
}

fn with_frontmatter(map: &Mapping, body: &str) -> String {
    format!("---\n{}---\n{body}", format_frontmatter_yaml(map))
}

/// Write a field choice, given as YAML such as `summary: Signs people in.`.
/// An empty choice removes the field.
fn set_field(content: &str, key: &str, result: &str) -> Result<String> {
    let (mut map, body) = frontmatter_parts(content)?;
    let chosen = parse_yaml_mapping(result)
        .with_context(|| format!("The choice for `{key}` must be YAML such as `{key}: value`"))?;
    let k = Value::String(key.to_string());
    match chosen.get(&k) {
        Some(v) if key == "status" => {
            let status = v.as_str().map(str::to_string).unwrap_or_default();
            set_status(&mut map, &status);
        }
        Some(v) => {
            map.insert(k, v.clone());
        }
        None => {
            map.remove(&k);
        }
    }
    Ok(with_frontmatter(&map, &body))
}

/// A generated note has no block: ours is in the note and the ledger holds
/// both bodies. Taking theirs or new text replaces the body and its hash.
fn write_ledger_only(
    content: &str,
    _entry: &LedgerEntry,
    result: &str,
    choice: &Choice,
) -> Result<String> {
    if matches!(choice, Choice::Ours) {
        return Ok(content.to_string());
    }
    let (mut map, _) = frontmatter_parts(content)?;
    let hash_key = Value::String("generated_hash".to_string());
    if map.contains_key(&hash_key) {
        map.insert(
            hash_key,
            Value::String(dt_index::vault::generated_body_hash(result)),
        );
    }
    Ok(with_frontmatter(&map, result))
}

/// Remove `doctrack/status/conflicted` from the tags. Returns whether it
/// was there.
fn remove_conflicted_tag(content: &str) -> (String, bool) {
    let Ok((mut map, body)) = frontmatter_parts(content) else {
        return (content.to_string(), false);
    };
    let tags_key = Value::String("tags".to_string());
    let Some(Value::Sequence(seq)) = map.get_mut(&tags_key) else {
        return (content.to_string(), false);
    };
    let before = seq.len();
    seq.retain(|v| v.as_str() != Some(CONFLICTED_TAG));
    if seq.len() == before {
        return (content.to_string(), false);
    }
    (with_frontmatter(&map, &body), true)
}

fn add_conflicted_tag(content: &str) -> Result<String> {
    let (mut map, body) = frontmatter_parts(content)?;
    let tags_key = Value::String("tags".to_string());
    let tag = Value::String(CONFLICTED_TAG.to_string());
    match map.get_mut(&tags_key) {
        Some(Value::Sequence(seq)) => {
            if seq.contains(&tag) {
                return Ok(content.to_string());
            }
            seq.push(tag);
        }
        _ => {
            map.insert(tags_key, Value::Sequence(vec![tag]));
        }
    }
    Ok(with_frontmatter(&map, &body))
}

pub fn format_apply(r: &ApplyReport) -> String {
    if r.applied {
        let mut out = format!(
            "Settled {} ({}) in {} with {}.",
            r.id,
            conflict::part_title(&r.part),
            r.note,
            r.choice
        );
        if !r.dropped.is_empty() {
            out.push_str(&format!(
                " Dropped on purpose: {}. Reason: {}.",
                r.dropped.join(", "),
                r.reason.as_deref().unwrap_or("")
            ));
        }
        if r.cleared_flag {
            out.push_str(" The note's conflicted tag is off.");
        }
        out
    } else {
        let mut out = format!(
            "Refused: choosing {} for {} would lose {} fact(s) from the other side:\n",
            r.choice,
            r.id,
            r.missing.len()
        );
        for m in &r.missing {
            out.push_str(&format!("- {m}\n"));
        }
        out.push_str(&format!(
            "Keep them in the text, or name each with `--drop <fact>` and give `--reason`. Attempts: {}.",
            r.attempts
        ));
        out
    }
}

// ---------------------------------------------------------------------------
// --defer and --flag
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct UpdateReport {
    pub id: String,
    pub note: String,
    pub status: String,
    pub attempts: u32,
    pub needs_decision: bool,
    pub message: String,
}

fn find_open(root: &Path, id: &str) -> Result<Open> {
    let loaded = load(root, true)?;
    loaded
        .open
        .into_iter()
        .find(|o| o.entry.id == id)
        .with_context(|| {
            format!(
                "No open conflict with id `{id}`. Run `doctrack resolve --list` to see the queue"
            )
        })
}

/// `doctrack resolve --defer <id> --note <text>`.
pub fn defer(root: &Path, id: &str, note: &str) -> Result<UpdateReport> {
    if note.trim().is_empty() {
        bail!("`--defer` needs `--note` to say what it waits on");
    }
    let vault_root = dt_index::vault_location::vault_root(root);
    let mut entry = find_open(root, id)?.entry;
    let now = now();
    entry.deferrals.push(Deferral {
        date: now.format("%Y-%m-%d").to_string(),
        note: note.trim().to_string(),
    });
    entry.attempts += 1;
    write_ledger_entry(&vault_root, &entry)?;
    Ok(UpdateReport {
        id: entry.id.clone(),
        note: entry.note.clone(),
        status: entry.status.clone(),
        attempts: entry.attempts,
        needs_decision: needs_decision(&entry, now),
        message: format!("Deferred {} in {}.", entry.id, entry.note),
    })
}

/// `doctrack resolve --flag <id> --reason <text>`: a judgment call the code
/// can't settle. The block stays and the note gets the conflicted tag.
pub fn flag(root: &Path, id: &str, reason: &str) -> Result<UpdateReport> {
    if reason.trim().is_empty() {
        bail!("`--flag` needs `--reason` to say why the code can't decide");
    }
    let vault_root = dt_index::vault_location::vault_root(root);
    let open = find_open(root, id)?;
    let mut entry = open.entry;
    entry.status = "flagged".to_string();
    entry.reason = reason.trim().to_string();
    write_ledger_entry(&vault_root, &entry)?;
    let content = fs::read_to_string(&open.note_path)?;
    let tagged = add_conflicted_tag(&content)?;
    if tagged != content {
        fs::write(&open.note_path, tagged)?;
    }
    let now = now();
    Ok(UpdateReport {
        id: entry.id.clone(),
        note: entry.note.clone(),
        status: entry.status.clone(),
        attempts: entry.attempts,
        needs_decision: needs_decision(&entry, now),
        message: format!(
            "Flagged {} in {}. The note is tagged {CONFLICTED_TAG} until it's settled.",
            entry.id, entry.note
        ),
    })
}

pub fn format_update(r: &UpdateReport) -> String {
    let mut out = r.message.clone();
    if r.needs_decision {
        out.push_str(" It now needs a decision from a person.");
    }
    out
}

// ---------------------------------------------------------------------------
// --auto
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct AutoCleared {
    pub id: String,
    pub note: String,
    pub part: String,
    pub kept: String,
    pub reason: String,
}

/// Settle each open conflict where the code now matches one side exactly.
/// `index` must be fully built, symbols included.
pub fn auto_clear(root: &Path, index: &Index) -> Result<Vec<AutoCleared>> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !ledger_dir(&vault_root).exists() && !vault_has_blocks(index) {
        return Ok(Vec::new());
    }
    let loaded = load(root, true)?;
    let mut cleared = Vec::new();
    for open in loaded.open {
        let part = open.entry.part.as_str();
        if open.block.is_none()
            || !(part.starts_with("section:") || part.starts_with("row:") || part == "preamble")
        {
            continue;
        }
        let Some((choice, reason)) = code_decides(root, index, &open.entry) else {
            continue;
        };
        let (winner, loser) = match choice {
            Choice::Ours => (&open.entry.ours.text, &open.entry.theirs.text),
            _ => (&open.entry.theirs.text, &open.entry.ours.text),
        };
        let winner_facts = note_facts(winner);
        let drops: Vec<String> = note_facts(loser)
            .into_iter()
            .filter(|f| !winner_facts.contains(f))
            .collect();
        let opts = ApplyOptions {
            id: open.entry.id.clone(),
            choice: choice.clone(),
            drops,
            reason: Some(reason.clone()),
        };
        let (id, note, part) = (
            open.entry.id.clone(),
            open.entry.note.clone(),
            open.entry.part.clone(),
        );
        let report = apply_open(&vault_root, open, &opts)?;
        if report.applied {
            cleared.push(AutoCleared {
                id,
                note,
                part,
                kept: choice.name().to_string(),
                reason,
            });
        }
    }
    Ok(cleared)
}

fn vault_has_blocks(index: &Index) -> bool {
    index
        .vault_notes
        .iter()
        .any(|n| !n.conflict_blocks.is_empty())
}

/// The side the code backs, with the reason, or `None` when it can't tell.
/// A side wins when every code reference only it makes exists and none of
/// the other side's own references do. Plain words in backticks don't count.
fn code_decides(root: &Path, index: &Index, entry: &LedgerEntry) -> Option<(Choice, String)> {
    let refs = |text: &str| -> BTreeSet<String> {
        code_spans(text)
            .into_iter()
            .filter(|s| looks_like_code(s))
            .collect()
    };
    let o = refs(&entry.ours.text);
    let t = refs(&entry.theirs.text);
    let only_o: Vec<&String> = o.difference(&t).collect();
    let only_t: Vec<&String> = t.difference(&o).collect();
    if only_o.is_empty() || only_t.is_empty() {
        return None;
    }
    let mut cache: HashMap<String, bool> = HashMap::new();
    let mut exists = |s: &str| -> bool {
        *cache
            .entry(s.to_string())
            .or_insert_with(|| !locate(root, index, s).is_empty())
    };
    let o_all = only_o.iter().all(|s| exists(s));
    let o_none = only_o.iter().all(|s| !exists(s));
    let t_all = only_t.iter().all(|s| exists(s));
    let t_none = only_t.iter().all(|s| !exists(s));
    let list = |v: &[&String]| {
        v.iter()
            .map(|s| format!("`{s}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if o_all && t_none {
        Some((
            Choice::Ours,
            format!(
                "The code has {} from ours and not {} from theirs.",
                list(&only_o),
                list(&only_t)
            ),
        ))
    } else if t_all && o_none {
        Some((
            Choice::Theirs,
            format!(
                "The code has {} from theirs and not {} from ours.",
                list(&only_t),
                list(&only_o)
            ),
        ))
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoReport {
    pub vault_exists: bool,
    pub cleared: Vec<AutoCleared>,
    pub still_open: usize,
}

/// `doctrack resolve --auto`.
pub fn auto(root: &Path) -> Result<AutoReport> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(AutoReport {
            vault_exists: false,
            cleared: Vec::new(),
            still_open: 0,
        });
    }
    let index = Index::new(root.to_path_buf(), vault_root);
    index.build()?;
    let cleared = auto_clear(root, &index)?;
    let still_open = load(root, false)?.open.len();
    Ok(AutoReport {
        vault_exists: true,
        cleared,
        still_open,
    })
}

pub fn format_auto(r: &AutoReport) -> String {
    if !r.vault_exists {
        return "No .doctrack/ vault found in this directory.".to_string();
    }
    let mut out = String::new();
    for c in &r.cleared {
        out.push_str(&format!(
            "Settled {} ({}) in {} with {}: {}\n",
            c.id,
            conflict::part_title(&c.part),
            c.note,
            c.kept,
            c.reason
        ));
    }
    out.push_str(&format!(
        "{} conflict(s) settled from the code, {} still open.",
        r.cleared.len(),
        r.still_open
    ));
    out
}

// ---------------------------------------------------------------------------
// validate and refresh
// ---------------------------------------------------------------------------

/// A warning about one note, from the ledger.
#[derive(Debug, Clone)]
pub struct LedgerWarning {
    /// Note path relative to the vault.
    pub note: String,
    pub kind: dt_index::validate::IssueKind,
    pub message: String,
}

/// Warnings `validate` adds from the ledger: generated notes waiting on a
/// rebuild (they have no block to warn about), and conflicts that need a
/// person.
pub fn ledger_warnings(root: &Path) -> Vec<LedgerWarning> {
    use dt_index::validate::IssueKind;
    let vault_root = dt_index::vault_location::vault_root(root);
    if !ledger_dir(&vault_root).exists() {
        return Vec::new();
    }
    let Ok(loaded) = load(root, false) else {
        return Vec::new();
    };
    let now = now();
    let mut out = Vec::new();
    for o in &loaded.open {
        let e = &o.entry;
        if o.block.is_none() {
            out.push(LedgerWarning {
                note: e.note.clone(),
                kind: IssueKind::OpenConflict,
                message: format!(
                    "OPEN CONFLICT: {} (whole note): both branches changed this generated note. Rebuild it, then run `doctrack resolve --apply {} --take ours`",
                    e.id, e.id
                ),
            });
        }
        if needs_decision(e, now) {
            out.push(LedgerWarning {
                note: e.note.clone(),
                kind: IssueKind::NeedsDecision,
                message: format!(
                    "NEEDS A DECISION: {} ({}) has been open {} day(s) with {} attempt(s). A person should pick a version: run `doctrack resolve --list` to see both",
                    e.id,
                    conflict::part_title(&e.part),
                    age_days(e, now),
                    e.attempts
                ),
            });
        }
    }
    out
}

/// A conflict `refresh` lists as needing a person.
#[derive(Debug, Clone, Serialize)]
pub struct DecisionNeeded {
    pub id: String,
    pub note: String,
    pub part: String,
    pub age_days: i64,
    pub attempts: u32,
}

/// For `refresh`: settle what the code decides, then list what is left and
/// which of it needs a person.
pub fn refresh_conflicts(
    root: &Path,
    index: &Index,
) -> Result<(Vec<AutoCleared>, usize, Vec<DecisionNeeded>)> {
    let cleared = auto_clear(root, index)?;
    let vault_root = dt_index::vault_location::vault_root(root);
    if !ledger_dir(&vault_root).exists() && cleared.is_empty() && !vault_has_blocks(index) {
        return Ok((cleared, 0, Vec::new()));
    }
    let loaded = load(root, false)?;
    let now = now();
    let decisions = loaded
        .open
        .iter()
        .filter(|o| needs_decision(&o.entry, now))
        .map(|o| DecisionNeeded {
            id: o.entry.id.clone(),
            note: o.entry.note.clone(),
            part: o.entry.part.clone(),
            age_days: age_days(&o.entry, now),
            attempts: o.entry.attempts,
        })
        .collect();
    Ok((cleared, loaded.open.len(), decisions))
}

/// `doctrack resolve --check`: the coverage check on four files, for evals
/// and scripts that resolve outside `--apply`.
#[derive(Debug, Clone, Serialize)]
pub struct FactCheck {
    /// Facts either side added that the result lacks and `--drop` didn't name.
    pub missing: Vec<String>,
    /// The `--drop` facts, as given.
    pub dropped: Vec<String>,
}

pub fn check_facts(
    base: Option<&str>,
    ours: &str,
    theirs: &str,
    result: &str,
    drops: &[String],
) -> FactCheck {
    FactCheck {
        missing: missing_facts(base, ours, theirs, result, drops),
        dropped: drops.to_vec(),
    }
}

pub fn format_check(r: &FactCheck) -> String {
    if r.missing.is_empty() {
        return "OK: the result keeps every fact either side added.\n".to_string();
    }
    let mut out = format!(
        "MISSING: the result loses {} fact(s) either side added:\n",
        r.missing.len()
    );
    for m in &r.missing {
        out.push_str(&format!("  - {m}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(created: &str, attempts: u32) -> LedgerEntry {
        LedgerEntry {
            schema: 1,
            id: "c00000001".into(),
            note: "features/auth.md".into(),
            part: "section:Details".into(),
            rule: "prose".into(),
            created: created.into(),
            base: None,
            ours: ConflictSide::default(),
            theirs: ConflictSide::default(),
            status: "open".into(),
            attempts,
            deferrals: Vec::new(),
            reason: String::new(),
        }
    }

    #[test]
    fn escalates_after_fourteen_days_or_three_attempts() {
        let now = DateTime::parse_from_rfc3339("2026-12-20T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert!(!needs_decision(&entry("2026-12-10T00:00:00Z", 0), now));
        assert!(needs_decision(&entry("2026-12-06T00:00:00Z", 0), now));
        assert!(needs_decision(&entry("2026-12-19T00:00:00Z", 3), now));
        assert_eq!(age_days(&entry("not a date", 0), now), 0);
    }

    #[test]
    fn plain_words_are_not_code_references() {
        assert!(looks_like_code("src/auth.rs"));
        assert!(looks_like_code("Index::build"));
        assert!(looks_like_code("refresh_token()"));
        assert!(looks_like_code("SessionStore"));
        assert!(looks_like_code("check_password"));
        assert!(!looks_like_code("true"));
        assert!(!looks_like_code("login"));
        assert!(!looks_like_code("cargo test"));
        assert_eq!(symbol_name("Index::build()"), Some("build"));
        assert_eq!(symbol_name("a.b.c"), Some("c"));
    }

    #[test]
    fn removing_a_block_leaves_one_gap() {
        let mut lines: Vec<String> = ["# A", "", "<!-- b -->", "<!-- /b -->", "", "text"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        remove_block_lines(&mut lines, 2, 4);
        assert_eq!(lines, vec!["# A", "", "text"]);
    }

    #[test]
    fn conflicted_tag_round_trips() {
        let note = "---\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n---\n# A\n";
        let tagged = add_conflicted_tag(note).unwrap();
        assert!(tagged.contains(CONFLICTED_TAG));
        assert_eq!(add_conflicted_tag(&tagged).unwrap(), tagged);
        let (back, cleared) = remove_conflicted_tag(&tagged);
        assert!(cleared);
        assert!(!back.contains(CONFLICTED_TAG));
        assert!(back.contains("doctrack/status/active"));
    }

    #[test]
    fn a_field_choice_sets_or_removes_the_field() {
        let note =
            "---\nsummary: Ours.\nstatus: active\ntags:\n  - doctrack/status/active\n---\n# A\n";
        let out = set_field(note, "summary", "summary: Theirs.\n").unwrap();
        assert!(out.contains("summary: Theirs."));
        let out = set_field(note, "summary", "").unwrap();
        assert!(!out.contains("summary:"));
        let out = set_field(note, "status", "status: draft\n").unwrap();
        assert!(out.contains("status: draft"));
        assert!(out.contains("doctrack/status/draft"));
        assert!(!out.contains("doctrack/status/active"));
    }
}
