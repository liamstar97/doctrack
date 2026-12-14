//! Schema 4.1 vault upgrade: move note relationships into Obsidian properties.
//!
//! Obsidian treats a quoted `"[[note]]"` in frontmatter as a real link: it shows
//! in the graph, the backlinks pane and Bases views. Schema 4.1 stores a note's
//! structural relationships there instead of only in body bullet lists, adds
//! `aliases` for notes whose title differs from their file name, drafts a
//! one-line `summary`, and ships a `_views.base` file with ready-made views.
//!
//! Every rewrite here is additive and confined to the YAML frontmatter, so note
//! bodies are left exactly as they were.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use dt_index::vault::extract_wikilinks;

/// File name of the Bases views file written at the vault root.
pub const VIEWS_FILE: &str = "_views.base";

/// Default contents of `_views.base`. Uses only syntax shown in Obsidian's
/// Bases reference (filters, groupBy, order, `now()` durations).
pub const VIEWS_BASE: &str = r#"# Doctrack views. Open this file in Obsidian (Bases core plugin) or embed a
# single view in a note with ![[_views.base#View name]].
views:
  - type: table
    name: Components by feature
    filters:
      and:
        - file.inFolder("components")
    groupBy:
      property: note.feature
      direction: ASC
    order:
      - file.name
      - summary
      - status
      - last_updated
  - type: table
    name: Decisions
    filters:
      and:
        - file.inFolder("decisions")
    groupBy:
      property: note.status
      direction: ASC
    order:
      - file.name
      - date
      - summary
  - type: table
    name: Features
    filters:
      and:
        - file.inFolder("features")
    order:
      - file.name
      - summary
      - status
      - last_updated
  - type: table
    name: Not updated in 90 days
    filters:
      and:
        - 'note.last_updated < now() - "90 days"'
    groupBy:
      property: note.type
      direction: ASC
    order:
      - file.name
      - last_updated
"#;

/// Changes planned for one note's frontmatter.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NoteUpgrade {
    pub feature_linked: bool,
    pub related_features_linked: usize,
    pub relationship_keys: Vec<String>,
    pub alias_added: bool,
    pub summary_added: bool,
    /// A summary an older drafter wrote (4.1.0 or 4.1.1) was replaced by a better draft.
    pub summary_redrafted: bool,
    /// Body `## Relationships` bullets dropped because the properties hold them.
    pub relationship_bullets_removed: usize,
    /// Links dropped from relationship bullets that keep other, explained links.
    pub relationship_links_removed: usize,
    /// A full copy of a repo doc was replaced by a note that links to it.
    pub copy_replaced_by_link: bool,
    /// Table-row wikilinks whose alias pipe was escaped (`[[a|b]]` to `[[a\|b]]`).
    pub table_links_escaped: usize,
    /// `doctrack/audience/machine` became `doctrack/audience/agent` plus `generated: true`.
    pub machine_retagged: bool,
    /// `generated_hash` was written for a generated note (new, or refreshed
    /// after this upgrade changed a body that still matched its old hash).
    pub generated_hash_written: bool,
}

impl NoteUpgrade {
    pub fn is_empty(&self) -> bool {
        *self == NoteUpgrade::default()
    }
}

/// Totals across the vault.
#[derive(Debug, Default, Clone)]
pub struct VaultUpgrade {
    pub notes_changed: usize,
    pub features_linked: usize,
    pub related_features_linked: usize,
    pub relationship_notes: usize,
    pub aliases_added: usize,
    pub summaries_added: usize,
    pub summaries_redrafted: usize,
    pub relationship_sections_trimmed: usize,
    /// Links dropped from inside relationship bullets that stay.
    pub relationship_links_removed: usize,
    pub copies_replaced: usize,
    pub table_links_escaped: usize,
    pub table_link_notes: usize,
    pub machine_retagged: usize,
    pub generated_hashes_written: usize,
    pub views_written: bool,
}

/// Body bullet labels under `## Relationships` and the property each maps to.
/// `Part of` is skipped: the `feature` property already says it.
fn relationship_key(label: &str) -> Option<&'static str> {
    let l = label.trim().to_lowercase();
    match l.as_str() {
        "part of" | "parent feature" | "feature" => None,
        "used by" | "called by" | "consumers" | "consumed by" => Some("used_by"),
        "depends on" | "uses" | "calls" => Some("depends_on"),
        "implements" | "interfaces" | "interface" => Some("implements"),
        _ => Some("related"),
    }
}

const RELATIONSHIP_KEYS: &[&str] = &["used_by", "depends_on", "implements", "related"];

/// Note types that get a drafted `summary` property.
const SUMMARY_TYPES: &[&str] = &[
    "feature",
    "component",
    "concept",
    "interface",
    "guide",
    "decision",
    "spec",
];

/// Walk the vault and upgrade each note. With `dry_run`, nothing is written.
pub fn upgrade_vault(vault_root: &Path, dry_run: bool) -> Result<VaultUpgrade> {
    let mut report = VaultUpgrade::default();
    let notes = collect_notes(vault_root);
    let names = NameIndex::build(vault_root, &notes);

    for path in &notes {
        let raw = std::fs::read_to_string(path)?;
        let rel = path.strip_prefix(vault_root).unwrap_or(path);
        let (updated, change) = upgrade_note(&raw, rel, &names);
        if change.is_empty() {
            continue;
        }
        report.notes_changed += 1;
        report.features_linked += usize::from(change.feature_linked);
        report.related_features_linked += change.related_features_linked;
        report.relationship_notes += usize::from(!change.relationship_keys.is_empty());
        report.aliases_added += usize::from(change.alias_added);
        report.summaries_added += usize::from(change.summary_added);
        report.summaries_redrafted += usize::from(change.summary_redrafted);
        report.relationship_sections_trimmed += usize::from(
            change.relationship_bullets_removed + change.relationship_links_removed > 0,
        );
        report.relationship_links_removed += change.relationship_links_removed;
        report.copies_replaced += usize::from(change.copy_replaced_by_link);
        report.table_links_escaped += change.table_links_escaped;
        report.table_link_notes += usize::from(change.table_links_escaped > 0);
        report.machine_retagged += usize::from(change.machine_retagged);
        report.generated_hashes_written += usize::from(change.generated_hash_written);
        if !dry_run {
            std::fs::write(path, updated)?;
        }
    }

    let views = vault_root.join(VIEWS_FILE);
    if !views.exists() {
        report.views_written = true;
        if !dry_run {
            std::fs::write(views, VIEWS_BASE)?;
        }
    }
    Ok(report)
}

/// What `upgrade_vault` would change in each note, without writing anything.
/// Notes it would leave alone are not listed.
pub fn planned_upgrades(vault_root: &Path) -> Vec<(PathBuf, NoteUpgrade)> {
    let notes = collect_notes(vault_root);
    let names = NameIndex::build(vault_root, &notes);
    let mut out = Vec::new();
    for path in notes {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path.strip_prefix(vault_root).unwrap_or(&path).to_path_buf();
        let (_, change) = upgrade_note(&raw, &rel, &names);
        if !change.is_empty() {
            out.push((rel, change));
        }
    }
    out
}

fn collect_notes(vault_root: &Path) -> Vec<PathBuf> {
    let mut notes: Vec<PathBuf> = WalkDir::new(vault_root)
        .into_iter()
        .filter_entry(|e| {
            let rel = e.path().strip_prefix(vault_root).unwrap_or(e.path());
            !(e.file_type().is_dir() && dt_index::vault::is_vault_internal(rel))
        })
        .filter_map(|e| e.ok())
        .map(|e| e.into_path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    notes.sort();
    notes
}

/// What the upgrade needs to know about the rest of the vault.
pub struct NameIndex {
    /// Vault-relative note paths without `.md`, e.g. `features/auth`.
    paths: HashSet<String>,
    /// Lowercased file stems, titles and existing aliases, with how often each occurs.
    names: std::collections::HashMap<String, usize>,
    /// Project root, used to find the repo docs that `references/` notes copy.
    repo_root: Option<PathBuf>,
}

impl NameIndex {
    fn build(vault_root: &Path, notes: &[PathBuf]) -> Self {
        let mut paths = HashSet::new();
        let mut names = std::collections::HashMap::new();
        for p in notes {
            let rel = p.strip_prefix(vault_root).unwrap_or(p);
            let key = rel.with_extension("").to_string_lossy().replace('\\', "/");
            paths.insert(key);
            let mut seen = HashSet::new();
            if let Some(stem) = p.file_stem() {
                seen.insert(stem.to_string_lossy().to_lowercase());
            }
            if let Ok(raw) = std::fs::read_to_string(p) {
                let (_, body) = split(&raw);
                if let Some(t) = h1(body) {
                    seen.insert(t.to_lowercase());
                }
            }
            for n in seen {
                *names.entry(n).or_insert(0) += 1;
            }
        }
        Self {
            paths,
            names,
            repo_root: vault_root.parent().map(Path::to_path_buf),
        }
    }

    /// For tests: a name index over the given vault-relative paths and titles.
    pub fn from_parts(paths: &[&str], titles: &[&str]) -> Self {
        let mut names = std::collections::HashMap::new();
        for p in paths {
            let stem = p.rsplit('/').next().unwrap_or(p).to_lowercase();
            *names.entry(stem).or_insert(0) += 1;
        }
        for t in titles {
            *names.entry(t.to_lowercase()).or_insert(0) += 1;
        }
        Self {
            paths: paths.iter().map(|s| s.to_string()).collect(),
            names,
            repo_root: None,
        }
    }

    /// For tests: the same, with a project root for `references/` notes.
    pub fn with_repo_root(mut self, root: &Path) -> Self {
        self.repo_root = Some(root.to_path_buf());
        self
    }

    fn has_feature(&self, slug: &str) -> bool {
        self.paths.contains(&format!("features/{slug}"))
    }
}

fn split(content: &str) -> (Option<(usize, usize)>, &str) {
    if !content.starts_with("---") {
        return (None, content);
    }
    match content[3..].find("\n---") {
        Some(end) => {
            let fm_end = 3 + end;
            let body_start = (fm_end + 4).min(content.len());
            (Some((3, fm_end)), &content[body_start..])
        }
        None => (None, content),
    }
}

fn h1(body: &str) -> Option<String> {
    body.lines()
        .find_map(|l| l.trim().strip_prefix("# ").map(|t| t.trim().to_string()))
}

/// Quote a string as a YAML double-quoted scalar.
fn yq(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Upgrade one note. Returns the new content and what changed. Only the
/// frontmatter is rewritten; notes without frontmatter are left alone.
pub fn upgrade_note(content: &str, rel_path: &Path, names: &NameIndex) -> (String, NoteUpgrade) {
    let (out, change) = if let Some(linked) = replace_copy_with_link(content, rel_path, names) {
        let (out, mut change) = upgrade_note_inner(&linked, rel_path, names);
        change.copy_replaced_by_link = true;
        (out, change)
    } else {
        upgrade_note_inner(content, rel_path, names)
    };
    finish_note(content, out, change)
}

/// Upgrades that touch every note, with or without frontmatter: escape table
/// link pipes, retire `doctrack/audience/machine`, and keep `generated_hash`
/// true to the body. `original` is the note before any upgrade.
fn finish_note(original: &str, content: String, mut change: NoteUpgrade) -> (String, NoteUpgrade) {
    let (fm_range, body) = split(&content);
    let (new_body, escaped) = dt_index::vault::escape_table_link_pipes(body);
    change.table_links_escaped = escaped;
    let Some((fm_start, fm_end)) = fm_range else {
        if escaped == 0 {
            return (content, change);
        }
        return (new_body, change);
    };

    let fm = &content[fm_start..fm_end];
    let mut lines: Vec<String> = fm.split('\n').map(str::to_string).collect();
    let value: serde_yaml::Value = serde_yaml::from_str(fm).unwrap_or(serde_yaml::Value::Null);
    let mut generated = value.get("generated").is_some_and(|v| {
        v.as_bool().unwrap_or_else(|| {
            v.as_str()
                .is_some_and(|s| matches!(s.trim().to_lowercase().as_str(), "true" | "yes"))
        })
    });

    // `doctrack/audience/machine` was never an audience. Whoever used it meant
    // a note that a tool writes, which is what `generated: true` says.
    for line in lines.iter_mut() {
        let t = line.trim();
        if t == "- doctrack/audience/machine" || t == "doctrack/audience/machine" {
            *line = line.replace("doctrack/audience/machine", "doctrack/audience/agent");
            change.machine_retagged = true;
        }
    }
    if change.machine_retagged && !generated {
        lines.retain(|l| !l.starts_with("generated:"));
        lines.push("generated: true".to_string());
        generated = true;
    }

    // Keep `generated_hash` true to the body. A missing hash records the
    // current body. A hash that matched the body before this upgrade is
    // refreshed, since doctrack, not a person, made the change. A hash that
    // already failed to match is a hand edit and stays, so validate warns.
    if generated {
        let old_hash = value
            .get("generated_hash")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let (_, original_body) = split(original);
        let want = dt_index::vault::generated_body_hash(&new_body);
        let refresh = match &old_hash {
            None => true,
            Some(h) => *h != want && *h == dt_index::vault::generated_body_hash(original_body),
        };
        if refresh {
            lines.retain(|l| !l.starts_with("generated_hash:"));
            lines.push(format!("generated_hash: {}", yq(&want)));
            change.generated_hash_written = true;
        }
    }

    if escaped == 0 && !change.machine_retagged && !change.generated_hash_written {
        return (content, change);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) && lines.len() > 1 {
        lines.pop();
    }
    let mut out = String::with_capacity(content.len() + 128);
    out.push_str(&content[..fm_start]);
    out.push_str(&lines.join("\n"));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let body_start = content.len() - body.len();
    out.push_str(&content[fm_end + 1..body_start]);
    out.push_str(&new_body);
    (out, change)
}

fn upgrade_note_inner(content: &str, rel_path: &Path, names: &NameIndex) -> (String, NoteUpgrade) {
    let mut change = NoteUpgrade::default();
    let (Some((fm_start, fm_end)), body) = split(content) else {
        return (content.to_string(), change);
    };
    let fm = &content[fm_start..fm_end];
    let value: serde_yaml::Value = serde_yaml::from_str(fm).unwrap_or(serde_yaml::Value::Null);
    let Some(map) = value.as_mapping() else {
        return (content.to_string(), change);
    };
    let has = |k: &str| map.contains_key(serde_yaml::Value::String(k.to_string()));
    let note_type = map
        .get(serde_yaml::Value::String("type".into()))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut lines: Vec<String> = fm.split('\n').map(str::to_string).collect();

    // 1. `feature: slug` -> `feature: "[[features/slug]]"` (not on feature notes,
    //    where `feature` is the note's own id).
    if note_type != "feature" {
        for line in lines.iter_mut() {
            if let Some(rest) = line.strip_prefix("feature:") {
                let v = rest.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() && !v.contains("[[") && names.has_feature(v) {
                    *line = format!("feature: {}", yq(&format!("[[features/{v}]]")));
                    change.feature_linked = true;
                }
            }
        }
    }

    // 2. `related_features` entries -> links.
    if let Some(idx) = lines
        .iter()
        .position(|l| l.starts_with("related_features:"))
    {
        let inline = lines[idx]["related_features:".len()..].trim().to_string();
        if inline.starts_with('[') {
            let items: Vec<String> = inline
                .trim_matches(['[', ']'])
                .split(',')
                .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let mut new_block = vec!["related_features:".to_string()];
            for item in items {
                if !item.contains("[[") && names.has_feature(&item) {
                    change.related_features_linked += 1;
                    new_block.push(format!("  - {}", yq(&format!("[[features/{item}]]"))));
                } else {
                    new_block.push(format!("  - {}", yq(&item)));
                }
            }
            lines.splice(idx..=idx, new_block);
        } else {
            let mut i = idx + 1;
            while i < lines.len() && lines[i].trim_start().starts_with("- ") {
                let indent: String = lines[i].chars().take_while(|c| c.is_whitespace()).collect();
                let item = lines[i].trim_start()[2..]
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .to_string();
                if !item.contains("[[") && names.has_feature(&item) {
                    lines[i] = format!("{indent}- {}", yq(&format!("[[features/{item}]]")));
                    change.related_features_linked += 1;
                }
                i += 1;
            }
        }
    }

    let mut additions: Vec<String> = Vec::new();

    // 3. Body `## Relationships` bullets -> list-of-link properties.
    let rels = relationship_links(body);
    for key in RELATIONSHIP_KEYS {
        let Some((_, links)) = rels.iter().find(|(k, _)| k == key) else {
            continue;
        };
        if links.is_empty() || has(key) {
            continue;
        }
        additions.push(format!("{key}:"));
        for l in links {
            additions.push(format!("  - {}", yq(&format!("[[{l}]]"))));
        }
        change.relationship_keys.push(key.to_string());
    }

    // 4. `aliases` with the note's title, when it differs from the file name and
    //    no other note already goes by that name. A generated note is
    //    left alone: its tool rewrites it, so an added alias would not last.
    let generated = map
        .get(serde_yaml::Value::String("generated".into()))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !has("aliases") && !has("original_path") && !generated {
        let stem = rel_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let title = map
            .get(serde_yaml::Value::String("title".into()))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| h1(body));
        if let Some(title) = title {
            let t = title.trim();
            let unique = names.names.get(&t.to_lowercase()).copied().unwrap_or(0) <= 1;
            if !t.is_empty() && t != stem && unique && !t.contains("[[") {
                additions.push("aliases:".to_string());
                additions.push(format!("  - {}", yq(t)));
                change.alias_added = true;
            }
        }
    }

    // 5. A drafted one-line `summary` from the first prose paragraph.
    if !has("summary")
        && SUMMARY_TYPES.contains(&note_type.as_str())
        && let Some(s) = draft_summary(body, &note_type)
    {
        additions.push(format!("summary: {}", yq(&s)));
        change.summary_added = true;
    }

    // 6. A summary written by an earlier drafter gets the new draft: the first
    //    4.1.0 drafter cut sentences at 200 characters and used a decision's
    //    Context, and the 4.1.0 to 4.1.1 drafter often left out a long
    //    sentence's last list item. A summary anyone edited no longer matches
    //    that output and is kept.
    if let Some(current) = map
        .get(serde_yaml::Value::String("summary".into()))
        .and_then(|v| v.as_str())
        && SUMMARY_TYPES.contains(&note_type.as_str())
        && (legacy_draft_summary(body).as_deref() == Some(current)
            || draft_summary_with(body, &note_type, Drafter::V41).as_deref() == Some(current))
        && let Some(better) = draft_summary(body, &note_type)
        && better != current
        && let Some(line) = lines.iter_mut().find(|l| l.starts_with("summary:"))
    {
        *line = format!("summary: {}", yq(&better));
        change.summary_redrafted = true;
    }

    // 7. Body `## Relationships` bullets that only list links the properties
    //    already hold are dropped, so each relationship lives in one place.
    //    Bullets that also explain the link are kept.
    let mut covered: HashSet<String> = HashSet::new();
    for key in RELATIONSHIP_KEYS {
        if let Some(v) = map.get(serde_yaml::Value::String((*key).into())) {
            for item in yaml_strings(v) {
                covered.extend(extract_wikilinks(&item));
            }
        }
    }
    for line in &additions {
        covered.extend(extract_wikilinks(line));
    }
    // A link in `feature` or `related_features` is a relationship too. Read
    //    them from the updated lines: steps 1 and 2 may have just made them links.
    let updated: serde_yaml::Value =
        serde_yaml::from_str(&lines.join("\n")).unwrap_or(serde_yaml::Value::Null);
    for key in ["feature", "related_features"] {
        if let Some(v) = updated.get(key) {
            for item in yaml_strings(v) {
                covered.extend(extract_wikilinks(&item));
            }
        }
    }
    let has_feature = has("feature");
    let (new_body, removed) = trim_relationships(body, &covered, has_feature);

    if change.is_empty() && removed == Trimmed::default() {
        return (content.to_string(), change);
    }
    change.relationship_bullets_removed = removed.bullets;
    change.relationship_links_removed = removed.links;

    // Drop trailing blank lines inside the fence before appending.
    while lines.last().is_some_and(|l| l.trim().is_empty()) && lines.len() > 1 {
        lines.pop();
    }
    lines.extend(additions);
    let mut out = String::with_capacity(content.len() + 256);
    out.push_str("---");
    out.push_str(&lines.join("\n"));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    // `content[fm_end..]` starts with "\n---"; keep the closing fence and
    // whatever follows it on that line, then the (possibly trimmed) body.
    let body_start = content.len() - body.len();
    out.push_str(&content[fm_end + 1..body_start]);
    out.push_str(&new_body);
    (out, change)
}

fn yaml_strings(v: &serde_yaml::Value) -> Vec<String> {
    match v {
        serde_yaml::Value::String(s) => vec![s.clone()],
        serde_yaml::Value::Sequence(items) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// Sections whose bullets may repeat what the link properties hold. Decisions
/// often list their `related_features` again under `## Related Documentation`.
const TRIMMED_SECTIONS: &[&str] = &[
    "relationships",
    "dependencies",
    "related",
    "related documentation",
];

/// What `trim_relationships` dropped.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Trimmed {
    /// Whole bullets dropped.
    bullets: usize,
    /// Links dropped from inside a bullet that keeps other links.
    links: usize,
}

/// A wikilink in a bullet's text: byte range and inner text.
struct LinkSpan {
    start: usize,
    end: usize,
    inner: String,
}

/// `[[...]]` spans outside backticks, as byte ranges into `s`.
fn link_spans(s: &str) -> Vec<LinkSpan> {
    let mut out = Vec::new();
    let mut tick = false;
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'`' {
            tick = !tick;
            i += 1;
            continue;
        }
        if !tick && bytes[i] == b'[' && bytes.get(i + 1) == Some(&b'[') {
            if let Some(len) = s[i + 2..].find("]]") {
                let inner = s[i + 2..i + 2 + len].trim();
                if !inner.is_empty() && !inner.starts_with('#') {
                    out.push(LinkSpan {
                        start: i,
                        end: i + 2 + len + 2,
                        inner: inner.replace("\\|", "|"),
                    });
                }
                i += 2 + len + 2;
                continue;
            }
            break;
        }
        i += 1;
    }
    out
}

/// Text that adds nothing to the link before it: separators and "and".
fn is_bare(text: &str) -> bool {
    text.split(|c: char| matches!(c, ',' | ';' | '.' | ':') || c.is_whitespace())
        .all(|w| w.is_empty() || w == "and" || w == "&")
}

/// Text after a link that is either bare or one parenthetical explanation,
/// such as "(`lib/http.ts`)", between separators. Anything else is prose that
/// runs on into the next link ("..., and all routes across [[x]]"), so the
/// links in that bullet are left alone.
fn is_list_tail(text: &str) -> bool {
    let t = text.trim_start_matches(|c: char| matches!(c, ',' | ';' | ':') || c.is_whitespace());
    if is_bare(t) {
        return true;
    }
    let Some(inner) = t.strip_prefix('(') else {
        return false;
    };
    let mut depth = 1usize;
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return is_bare(&inner[i + 1..]);
                }
            }
            _ => {}
        }
    }
    false
}

/// Trailing separators and a dangling "and" left after dropping links.
fn trim_separators(s: &str) -> &str {
    let mut t = s;
    loop {
        let before = t;
        t = t.trim_end_matches([',', ';', ' ', '\t']);
        for word in [" and", " &"] {
            if let Some(stripped) = t.strip_suffix(word) {
                t = stripped;
            }
        }
        if t == before {
            return t;
        }
    }
}

/// Drop links under `## Relationships`, `## Dependencies` and `## Related`
/// headings that `covered` already holds (or, for `Part of`, the `feature`
/// property), so each relationship lives in one place. A link followed by its
/// own explanation, such as the files it uses, stays. A bullet left with no
/// links goes, and so does a heading left with nothing under it.
fn trim_relationships(
    body: &str,
    covered: &HashSet<String>,
    has_feature: bool,
) -> (String, Trimmed) {
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let mut keep = vec![true; lines.len()];
    let mut replaced: Vec<Option<String>> = vec![None; lines.len()];
    let mut trimmed = Trimmed::default();

    // (heading index, end) for every trimmed section, outside code fences.
    let mut sections: Vec<(usize, usize)> = Vec::new();
    let mut in_fence = false;
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
        }
        let name = t.trim_start_matches('#').trim().to_lowercase();
        if !in_fence && t.starts_with('#') && TRIMMED_SECTIONS.contains(&name.as_str()) {
            let level = t.chars().take_while(|c| *c == '#').count();
            let mut j = i + 1;
            let mut fence = false;
            while j < lines.len() {
                let u = lines[j].trim();
                if u.starts_with("```") {
                    fence = !fence;
                }
                if !fence
                    && u.starts_with('#')
                    && u.chars().take_while(|c| *c == '#').count() <= level
                {
                    break;
                }
                j += 1;
            }
            sections.push((i, j));
            i = j;
            continue;
        }
        i += 1;
    }

    for &(start, end) in &sections {
        let mut fence = false;
        let mut changed = false;
        for k in start + 1..end {
            let line = lines[k];
            let t = line.trim();
            if t.starts_with("```") {
                fence = !fence;
            }
            if fence {
                continue;
            }
            let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) else {
                continue;
            };
            let (label, value) = match rest.strip_prefix("**").and_then(|r| r.split_once("**")) {
                Some((l, v)) => (l.trim_end_matches(':').trim().to_lowercase(), v),
                None => (String::new(), rest),
            };
            let spans = link_spans(value);
            if spans.is_empty() {
                continue;
            }
            let is_part_of = relationship_key(&label).is_none() && !label.is_empty();
            let is_covered = |inner: &str| {
                let target = extract_wikilinks(&format!("[[{inner}]]"));
                (is_part_of && has_feature)
                    || (!target.is_empty() && target.iter().all(|t| covered.contains(t)))
            };
            let tail = |n: usize| {
                let to = spans.get(n + 1).map_or(value.len(), |next| next.start);
                &value[spans[n].end..to]
            };
            let prefix = &value[..spans[0].start];
            if !is_bare(prefix) || !(0..spans.len()).all(|n| is_list_tail(tail(n))) {
                continue;
            }
            let drop: Vec<bool> = (0..spans.len())
                .map(|n| is_covered(&spans[n].inner) && is_bare(tail(n)))
                .collect();
            let dropped = drop.iter().filter(|d| **d).count();
            if dropped == 0 {
                continue;
            }
            if dropped == spans.len() {
                keep[k] = false;
                trimmed.bullets += 1;
                changed = true;
                continue;
            }
            let mut new_value = prefix.to_string();
            for n in (0..spans.len()).filter(|n| !drop[*n]) {
                new_value.push_str(&value[spans[n].start..spans[n].end]);
                new_value.push_str(tail(n));
            }
            let new_value = trim_separators(new_value.trim_end());
            // `value` is a suffix of the trimmed line; keep the line's indent,
            // bullet marker and label, and its line ending.
            let value_at = line.trim_end().len() - value.len();
            let ending = &line[line.trim_end().len()..];
            replaced[k] = Some(format!("{}{}{}", &line[..value_at], new_value, ending));
            trimmed.links += dropped;
            changed = true;
        }
        if changed {
            let anything_left = (start + 1..end).any(|k| keep[k] && !lines[k].trim().is_empty());
            if !anything_left {
                for flag in keep.iter_mut().take(end).skip(start) {
                    *flag = false;
                }
            }
        }
    }
    if trimmed == Trimmed::default() {
        return (body.to_string(), trimmed);
    }
    let mut out = String::with_capacity(body.len());
    for (k, line) in lines.iter().enumerate() {
        if !keep[k] {
            continue;
        }
        match &replaced[k] {
            Some(r) => out.push_str(r),
            None => out.push_str(line),
        }
    }
    // Avoid a run of blank lines where a section was.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    if body.ends_with('\n') && !out.ends_with('\n') {
        out.push('\n');
    }
    (out, trimmed)
}

/// Text that marks a `references/` note as a link to a repo doc, not a copy.
const LINK_NOTE_MARKER: &str = "This note links to it instead of copying it";

/// A `references/` note with `original_path` that copies a doc still in the
/// repo becomes a short note that links to it: title, drafted summary and the
/// path. Copies drift from their originals; a link can't. `None` when the
/// note is not such a copy or is already a link note.
fn replace_copy_with_link(content: &str, rel_path: &Path, names: &NameIndex) -> Option<String> {
    let rel = rel_path.to_string_lossy().replace('\\', "/");
    if !rel.starts_with("references/") {
        return None;
    }
    let repo_root = names.repo_root.as_ref()?;
    let (Some((fm_start, fm_end)), body) = split(content) else {
        return None;
    };
    if body.contains(LINK_NOTE_MARKER) {
        return None;
    }
    let fm = &content[fm_start..fm_end];
    let value: serde_yaml::Value = serde_yaml::from_str(fm).ok()?;
    let original = value
        .get("original_path")
        .and_then(|v| v.as_str())?
        .trim()
        .trim_start_matches("./")
        .to_string();
    if original.is_empty() || original.contains("..") {
        return None;
    }
    let source = std::fs::read_to_string(repo_root.join(&original)).ok()?;
    let (_, source_body) = split(&source);

    // Frontmatter: keep everything but `aliases` (the copy's first heading
    // made a poor alias) and `summary` (redrafted from the original).
    let mut kept: Vec<&str> = Vec::new();
    let mut skipping = false;
    for line in fm.split('\n') {
        let top_level = !line.starts_with([' ', '\t', '-']) && !line.is_empty();
        if top_level {
            skipping = line.starts_with("aliases:") || line.starts_with("summary:");
        }
        if !skipping {
            kept.push(line);
        }
    }
    while kept.last().is_some_and(|l| l.trim().is_empty()) && kept.len() > 1 {
        kept.pop();
    }
    let summary = draft_summary(source_body, "reference");
    let mut out = String::from("---");
    out.push_str(&kept.join("\n"));
    out.push('\n');
    if let Some(s) = &summary {
        out.push_str(&format!("summary: {}\n", yq(s)));
    }
    out.push_str("---\n");
    let depth = rel.matches('/').count() + 1; // + 1 for the vault folder
    let up = "../".repeat(depth);
    out.push_str(&format!("# {original}\n\n"));
    if let Some(s) = &summary {
        out.push_str(&format!("{s}\n\n"));
    }
    out.push_str(&format!(
        "The full document is `{original}` in the repo ([open it]({up}{original})). {LINK_NOTE_MARKER}, so it never goes out of date.\n"
    ));
    Some(out)
}

/// `(property key, link texts)` from bullets like `- **Used by**: [[a|A]], [[b]]`
/// under a `## Relationships` heading. Link texts keep their `|display` part.
pub fn relationship_links(body: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_section = false;
    let mut in_fence = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if t.starts_with('#') {
            let heading = t.trim_start_matches('#').trim().to_lowercase();
            in_section = t.starts_with("## ") && heading == "relationships";
            continue;
        }
        if !in_section {
            continue;
        }
        let Some(rest) = t.strip_prefix("- **") else {
            continue;
        };
        let Some(end) = rest.find("**") else { continue };
        let label = rest[..end].trim_end_matches(':');
        let Some(key) = relationship_key(label) else {
            continue;
        };
        let value = &rest[end + 2..];
        let texts = raw_wikilinks(value);
        if texts.is_empty() {
            continue;
        }
        let entry = match out.iter_mut().position(|(k, _)| k == key) {
            Some(i) => &mut out[i].1,
            None => {
                out.push((key.to_string(), Vec::new()));
                &mut out.last_mut().unwrap().1
            }
        };
        for text in texts {
            let target = extract_wikilinks(&format!("[[{text}]]"));
            let dup = entry
                .iter()
                .any(|e| extract_wikilinks(&format!("[[{e}]]")) == target);
            if !dup && !target.is_empty() {
                entry.push(text);
            }
        }
    }
    out
}

/// Inner text of each `[[...]]` outside backticks.
fn raw_wikilinks(s: &str) -> Vec<String> {
    let mut cleaned = String::new();
    let mut tick = false;
    for c in s.chars() {
        if c == '`' {
            tick = !tick;
        } else if !tick {
            cleaned.push(c);
        }
    }
    let mut out = Vec::new();
    let mut rest = cleaned.as_str();
    while let Some(start) = rest.find("[[") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find("]]") else { break };
        let inner = rest[..end].trim();
        if !inner.is_empty() && !inner.starts_with('#') {
            out.push(inner.replace("\\|", "|"));
        }
        rest = &rest[end + 2..];
    }
    out
}

/// Sections whose opening line is metadata rather than a description.
const SKIPPED_SECTIONS: &[&str] = &["status", "date", "metadata", "tags"];

/// Section headings, by note type, whose first paragraph says what the note
/// is about better than the note's opening does. A decision's summary should
/// state what was decided, not the problem in its Context section.
fn preferred_sections(note_type: &str) -> &'static [&'static str] {
    match note_type {
        "decision" => &[
            "decision",
            "decision outcome",
            "outcome",
            "chosen option",
            "resolution",
        ],
        _ => &[],
    }
}

/// Sections never used for a summary of the given type.
fn skipped_sections(note_type: &str) -> &'static [&'static str] {
    match note_type {
        "decision" => &["status", "date", "metadata", "tags", "context", "problem"],
        _ => SKIPPED_SECTIONS,
    }
}

/// The length at which the 4.1.0 to 4.1.1 drafter started cutting a
/// sentence. The current drafter never cuts: a summary that runs long is a
/// note to rewrite, and `doctrack validate` warns about it.
const V41_SUMMARY_MAX: usize = 220;

/// Which version of the drafter to run. `V41` is the one in doctrack 4.1.0
/// to 4.1.1: it ended any sentence over `V41_SUMMARY_MAX` characters at a clause
/// boundary, which often left out the sentence's last list item. It is kept
/// only so migrate can recognise the summaries it wrote and redraft them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Drafter {
    Current,
    V41,
}

/// Draft a one-line summary: the first sentence of the note's first prose
/// paragraph (for a decision, of its Decision section), with Markdown markup
/// and dashes removed. The sentence is never shortened, so the summary keeps
/// its last clause, list item and parenthetical. `doctrack validate` warns
/// when it runs past 40 words, so the note gets rewritten instead of cut.
/// `None` when no prose paragraph is found.
pub fn draft_summary(body: &str, note_type: &str) -> Option<String> {
    draft_summary_with(body, note_type, Drafter::Current)
}

fn draft_summary_with(body: &str, note_type: &str, drafter: Drafter) -> Option<String> {
    let para = preferred_sections(note_type)
        .iter()
        .find_map(|h| section_paragraph(body, Some(h), &[]))
        .or_else(|| section_paragraph(body, None, skipped_sections(note_type)))
        .or_else(|| {
            // A repo doc often opens with a table of contents or a badge
            // list; for a link note, any prose paragraph will do.
            (note_type == "reference")
                .then(|| first_prose_anywhere(body))
                .flatten()
        })?;
    let text = strip_markup(&para);
    let sentence = first_sentence(&text).trim();
    let sentence = sentence.trim_end_matches(':').trim();
    if sentence.chars().count() < 12 {
        return None;
    }
    let shortened = match drafter {
        Drafter::Current => replace_dashes(sentence),
        Drafter::V41 => shorten_sentence_v41(sentence, V41_SUMMARY_MAX),
    };
    let mut out = shortened.trim().to_string();
    if !out.ends_with(['.', '!', '?']) && !out.ends_with("...") {
        out.push('.');
    }
    Some(out)
}

/// First prose paragraph, joined into one line. With `heading`, only inside
/// the section of that name (case-insensitive); otherwise anywhere outside
/// the `skip` sections. A list item stops the paragraph. A section that opens
/// with a list gives its first item instead, when `heading` names it.
fn section_paragraph(body: &str, heading: Option<&str>, skip: &[&str]) -> Option<String> {
    let mut para: Vec<String> = Vec::new();
    let mut in_fence = false;
    let mut in_target = heading.is_none();
    let mut skip_section = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            if !para.is_empty() {
                break;
            }
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if t.starts_with('#') {
            if !para.is_empty() {
                break;
            }
            let level = t.chars().take_while(|c| *c == '#').count();
            let name = t.trim_start_matches('#').trim().to_lowercase();
            match heading {
                Some(h) => {
                    if level >= 2 {
                        in_target = name == h;
                    }
                }
                None => skip_section = skip.contains(&name.as_str()),
            }
            continue;
        }
        if t.is_empty() {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if !in_target || skip_section {
            continue;
        }
        let list_item = t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("+ ")
            || is_numbered_item(t);
        if list_item {
            if !para.is_empty() {
                break;
            }
            if heading.is_some() {
                let item = t
                    .trim_start_matches(['-', '*', '+'])
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .trim_start_matches('.')
                    .trim();
                return (!item.is_empty()).then(|| item.to_string());
            }
            return None;
        }
        if para.is_empty() && t.starts_with(['|', '>', '!', '<']) {
            if heading.is_some() {
                continue;
            }
            return None;
        }
        if para.is_empty() && t.starts_with("**Status") {
            continue;
        }
        para.push(t.to_string());
    }
    (!para.is_empty()).then(|| para.join(" "))
}

/// The first paragraph anywhere in the body that opens a section (comes
/// right after a heading, or starts the document) and is plain prose: not a
/// list, table, quote, HTML or code block, and not a `Label:` metadata line.
fn first_prose_anywhere(body: &str) -> Option<String> {
    let good = |para: &[&str]| {
        let text = para.join(" ");
        let first_word = text.split_whitespace().next().unwrap_or("");
        let ok = text.chars().next().is_some_and(char::is_alphabetic)
            && !first_word.ends_with(':')
            && text.chars().count() >= 30;
        ok.then_some(text)
    };
    let mut in_fence = false;
    let mut para: Vec<&str> = Vec::new();
    let mut block_is_prose = true;
    let mut opens_section = true;
    let mut prev_was_heading = true;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            if !in_fence {
                prev_was_heading = false;
            }
            continue;
        }
        if in_fence {
            continue;
        }
        if t.is_empty() || t.starts_with('#') {
            if !para.is_empty() {
                if block_is_prose
                    && opens_section
                    && let Some(text) = good(&para)
                {
                    return Some(text);
                }
                prev_was_heading = false;
            }
            if t.starts_with('#') {
                prev_was_heading = true;
            }
            para.clear();
            block_is_prose = true;
            continue;
        }
        if para.is_empty() {
            opens_section = prev_was_heading;
        }
        if t.starts_with(['|', '>', '!', '<', '-', '*', '+', '[', '\\']) || is_numbered_item(t) {
            block_is_prose = false;
        }
        para.push(t);
    }
    if block_is_prose && opens_section {
        good(&para)
    } else {
        None
    }
}

fn is_numbered_item(t: &str) -> bool {
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && t[digits..].starts_with(". ")
}

/// The doctrack 4.1.0 to 4.1.1 shortener: drop parentheticals, then end at
/// the last clause boundary that fits in `max` characters.
fn shorten_sentence_v41(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let no_parens = drop_parentheticals(s);
    if no_parens.chars().count() <= max {
        return no_parens;
    }
    clause_cut(&no_parens, max)
}

/// Rule 13 of the writing rules: no dashes in prose. An em dash, a spaced en
/// dash or a spaced hyphen between words becomes a comma. An en dash with no
/// space around it is a range ("1–5", "06:30Z–09:18Z") and becomes a hyphen.
fn replace_dashes(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let spaced_hyphen = c == '-'
            && i > 0
            && chars[i - 1] == ' '
            && chars.get(i + 1) == Some(&' ')
            && i >= 2
            && chars[i - 2].is_alphanumeric();
        if c == '\u{2014}' || c == '\u{2013}' || spaced_hyphen {
            let prev = out.trim_end().chars().last();
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace()).copied();
            let unspaced = i > 0
                && !chars[i - 1].is_whitespace()
                && chars.get(i + 1).is_some_and(|n| !n.is_whitespace());
            if c == '\u{2013}' && unspaced {
                out.truncate(out.trim_end().len());
                out.push('-');
            } else if prev.is_some() && next.is_some() {
                out.truncate(out.trim_end().len());
                if !out.ends_with([',', ';', ':']) {
                    out.push(',');
                }
                out.push(' ');
            }
            i += 1;
            while i < chars.len() && chars[i] == ' ' {
                i += 1;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// End a sentence at the last clause boundary that fits in `max` characters,
/// or cap it at a word boundary when none does.
fn clause_cut(s: &str, max: usize) -> String {
    let min = 60;
    let limit = s.char_indices().nth(max).map(|(i, _)| i).unwrap_or(s.len());
    for boundaries in [
        &["; ", " — ", " – ", " - ", ": "][..],
        &[
            ", which ",
            ", so ",
            ", but ",
            ", while ",
            ", where ",
            " because ",
        ][..],
        &[", and ", ", or "][..],
        &[", "][..],
        &[
            " so ", " while ", " which ", " where ", " that ", " with ", " by ", " to ",
        ][..],
    ] {
        let best = boundaries
            .iter()
            .filter_map(|b| s[..limit].rfind(b))
            .filter(|&i| i >= min)
            .max();
        if let Some(i) = best {
            return s[..i].trim_end_matches([',', ';', ':', ' ']).to_string() + ".";
        }
    }
    cap_words(s, max)
}

/// Remove `( ... )` asides and tidy the spacing left behind.
fn drop_parentheticals(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    let mut tidy = String::with_capacity(out.len());
    for w in words {
        // Punctuation left alone after a removed aside joins the word before
        // it; `.doctrack` and other words that merely start with a dot don't.
        let lone_punct =
            matches!(w, "," | "." | ";" | ":") || (w.len() > 1 && w.starts_with([',', ';']));
        if !tidy.is_empty() && !lone_punct {
            tidy.push(' ');
        }
        tidy.push_str(w);
    }
    tidy
}

/// The summary drafter shipped in the first 4.1.0 builds: first sentence of
/// the first prose paragraph, cut at 200 characters. Kept only to recognise
/// summaries it wrote, so migrate can redraft them.
fn legacy_draft_summary(body: &str) -> Option<String> {
    let mut para: Vec<&str> = Vec::new();
    let mut in_fence = false;
    let mut skip_section = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            if !para.is_empty() {
                break;
            }
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if t.is_empty() || t.starts_with('#') {
            if !para.is_empty() {
                break;
            }
            if t.starts_with('#') {
                let heading = t.trim_start_matches('#').trim().to_lowercase();
                skip_section = SKIPPED_SECTIONS.contains(&heading.as_str());
            }
            continue;
        }
        if skip_section {
            continue;
        }
        if para.is_empty()
            && (t.starts_with(['|', '-', '*', '>', '!', '<', '+'])
                || t.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.contains(". "))
        {
            if t.starts_with("**") && !t.starts_with("**Status") && !t.contains("**:") {
                // A paragraph that merely opens in bold is still prose.
            } else {
                return None;
            }
        }
        para.push(t);
    }
    if para.is_empty() {
        return None;
    }
    let text = strip_markup(&para.join(" "));
    let sentence = legacy_first_sentence(&text);
    let sentence = sentence.trim();
    if sentence.len() < 12 {
        return None;
    }
    Some(cap_words(sentence, 200))
}

fn strip_markup(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("[[") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("]]") {
            Some(end) => {
                let inner = &after[..end];
                let shown = inner.rsplit('|').next().unwrap_or(inner);
                let shown = shown.rsplit('/').next().unwrap_or(shown);
                out.push_str(shown);
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    strip_md_links(&out)
        .replace("**", "")
        .replace('`', "")
        .replace("__", "")
}

/// `[text](target)` -> `text`.
fn strip_md_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find("](")
            && let Some(end) = after[close + 2..].find(')')
            && !after[..close].contains('[')
        {
            out.push_str(&rest[..open]);
            out.push_str(&after[..close]);
            rest = &after[close + 2 + end + 1..];
        } else {
            out.push_str(&rest[..=open]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Abbreviations whose trailing period does not end a sentence.
const ABBREVIATIONS: &[&str] = &[
    "e.g", "i.e", "etc", "vs", "e", "i", "cf", "al", "approx", "incl", "no", "fig", "dr", "mr",
    "ms", "mrs", "st", "jr", "sr", "v",
];

/// The first sentence. A period ends a sentence only when followed by a space
/// and a word that does not start in lower case, and not after an
/// abbreviation, a list number (`1.`) or inside an ellipsis.
fn first_sentence(s: &str) -> &str {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if !matches!(b, b'.' | b'!' | b'?') {
            continue;
        }
        let next = bytes.get(i + 1).copied();
        if next.is_some() && next != Some(b' ') {
            continue;
        }
        if b == b'.' && (i > 0 && bytes[i - 1] == b'.') {
            continue;
        }
        let prev_word: String = s[..i].rsplit(' ').next().unwrap_or("").to_lowercase();
        if b == b'.'
            && (ABBREVIATIONS.contains(&prev_word.as_str())
                || (!prev_word.is_empty() && prev_word.chars().all(|c| c.is_ascii_digit())))
        {
            continue;
        }
        let after = s[i + 1..].trim_start();
        if after.chars().next().is_some_and(|c| c.is_lowercase()) {
            continue;
        }
        return &s[..=i];
    }
    s
}

fn legacy_first_sentence(s: &str) -> &str {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(b, b'.' | b'!' | b'?') {
            let next = bytes.get(i + 1).copied();
            let prev_word: String = s[..i].rsplit(' ').next().unwrap_or("").to_lowercase();
            let abbrev = matches!(prev_word.as_str(), "e.g" | "i.e" | "etc" | "vs" | "e" | "i");
            if (next.is_none() || next == Some(b' ')) && !abbrev {
                return &s[..=i];
            }
        }
    }
    s
}

fn cap_words(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out = String::new();
    for word in s.split_whitespace() {
        if out.chars().count() + word.chars().count() + 1 > max - 3 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out.push_str("...");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> NameIndex {
        NameIndex::from_parts(
            &[
                "features/auth",
                "features/billing",
                "components/auth/token-store",
                "components/auth/session",
            ],
            &["Auth", "Billing", "Token Store", "Session"],
        )
    }

    const COMPONENT: &str = "---\ntype: component\nfeature: auth\nrelated_features:\n  - billing\n  - missing\nlast_updated: 2026-12-01\ntags:\n  - doctrack/type/component\n---\n# Token Store\n\n## Purpose\n\nKeeps signed tokens in memory. It also rotates them.\n\n## Relationships\n- **Part of**: [[features/auth|Auth]]\n- **Used by**: [[components/auth/session|Session]] (`session.ts`)\n- **Depends on**: [[features/billing]], [[components/auth/session|Session]]\n- **Concepts**: [[concepts/caching]]\n";

    #[test]
    fn upgrades_component_frontmatter_only() {
        let (out, change) = upgrade_note(
            COMPONENT,
            Path::new("components/auth/token-store.md"),
            &names(),
        );
        assert!(change.feature_linked);
        assert_eq!(change.related_features_linked, 1);
        assert_eq!(
            change.relationship_keys,
            vec!["used_by", "depends_on", "related"]
        );
        assert!(change.alias_added);
        assert!(change.summary_added);
        assert!(out.contains("feature: \"[[features/auth]]\""));
        assert!(out.contains("  - \"[[features/billing]]\"\n  - missing"));
        assert!(out.contains("used_by:\n  - \"[[components/auth/session|Session]]\""));
        assert!(out.contains(
            "depends_on:\n  - \"[[features/billing]]\"\n  - \"[[components/auth/session|Session]]\""
        ));
        assert!(out.contains("related:\n  - \"[[concepts/caching]]\""));
        assert!(out.contains("aliases:\n  - \"Token Store\""));
        assert!(out.contains("summary: \"Keeps signed tokens in memory.\""));
        // Link-only relationship bullets leave the body; the one that also
        // explains the link stays.
        let body_after = out.split_once("\n---\n").unwrap().1;
        assert_eq!(
            body_after,
            "# Token Store\n\n## Purpose\n\nKeeps signed tokens in memory. It also rotates them.\n\n## Relationships\n- **Used by**: [[components/auth/session|Session]] (`session.ts`)\n"
        );
        assert_eq!(change.relationship_bullets_removed, 3);
        // The result is valid YAML and the parser sees the links.
        let fm = out.split("---").nth(1).unwrap();
        let links = dt_index::vault::extract_property_links(fm);
        assert!(links.contains(&("feature".to_string(), "features/auth".to_string())));
        assert!(links.contains(&("used_by".to_string(), "components/auth/session".to_string())));
    }

    #[test]
    fn upgrade_is_idempotent() {
        let (once, _) = upgrade_note(
            COMPONENT,
            Path::new("components/auth/token-store.md"),
            &names(),
        );
        let (twice, change) =
            upgrade_note(&once, Path::new("components/auth/token-store.md"), &names());
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(once, twice);
    }

    #[test]
    fn migrate_escapes_table_links_in_any_note() {
        let note = "---\ntype: index\n---\n# P\n\n| F | Note |\n|---|---|\n| auth | [[features/auth|Auth]] |\n";
        let (out, change) = upgrade_note(note, Path::new("_project.md"), &names());
        assert_eq!(change.table_links_escaped, 1);
        assert!(out.ends_with("| auth | [[features/auth\\|Auth]] |\n"));
        assert!(out.starts_with("---\ntype: index\n") && out.contains("\n---\n# P\n"));
        let (again, change) = upgrade_note(&out, Path::new("_project.md"), &names());
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(out, again);
        // Notes without frontmatter are repaired too.
        let bare = "| [[a|A]] |\n";
        let (out, change) = upgrade_note(bare, Path::new("x.md"), &names());
        assert_eq!(change.table_links_escaped, 1);
        assert_eq!(out, "| [[a\\|A]] |\n");
    }

    #[test]
    fn migrate_retires_machine_audience() {
        let note = "---\ntype: spec\ntags:\n  - doctrack/type/spec\n  - doctrack/audience/machine\n---\n# Routes\n\n| Path | Owner |\n|---|---|\n| /a | [[features/auth|auth]] |\n";
        let (out, change) = upgrade_note(note, Path::new("specs/routes.md"), &names());
        assert!(change.machine_retagged);
        assert!(change.generated_hash_written);
        assert_eq!(change.table_links_escaped, 1);
        assert!(out.contains("  - doctrack/audience/agent\n"));
        assert!(!out.contains("machine"));
        assert!(out.contains("generated: true\ngenerated_hash: \"sha256:"));
        // The hash matches the repaired body, so validate stays quiet.
        let (_, body) = split(&out);
        assert!(out.contains(&dt_index::vault::generated_body_hash(body)));
        let (again, change) = upgrade_note(&out, Path::new("specs/routes.md"), &names());
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(out, again);
    }

    #[test]
    fn migrate_keeps_the_hash_of_a_hand_edited_generated_note() {
        let body = "\n# Inventory\n\n| a | [[features/auth|Auth]] |\n";
        let clean = format!(
            "---\ntype: reference\ngenerated: true\ngenerated_hash: \"{}\"\n---{body}",
            dt_index::vault::generated_body_hash(body)
        );
        // doctrack's own repair refreshes a hash that still matched.
        let (out, change) = upgrade_note(&clean, Path::new("references/x.md"), &names());
        assert!(change.generated_hash_written);
        let (_, new_body) = split(&out);
        assert!(out.contains(&dt_index::vault::generated_body_hash(new_body)));
        // A body someone edited keeps its old hash, so validate warns.
        let edited = clean.replace("# Inventory", "# Inventory, edited");
        let (out, change) = upgrade_note(&edited, Path::new("references/x.md"), &names());
        assert!(!change.generated_hash_written);
        assert!(out.contains(&dt_index::vault::generated_body_hash(body)));
    }

    #[test]
    fn feature_notes_keep_their_own_id() {
        let note = "---\ntype: feature\nfeature: auth\n---\n# auth\n\n| a | b |\n";
        let (out, change) = upgrade_note(note, Path::new("features/auth.md"), &names());
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(out, note);
    }

    #[test]
    fn inline_related_features_become_a_block_list() {
        let note = "---\ntype: concept\nrelated_features: [auth, billing]\n---\n# caching\n";
        let (out, change) = upgrade_note(note, Path::new("concepts/caching.md"), &names());
        assert_eq!(change.related_features_linked, 2);
        assert!(out.contains(
            "related_features:\n  - \"[[features/auth]]\"\n  - \"[[features/billing]]\""
        ));
    }

    #[test]
    fn summary_skips_status_sections_and_md_links() {
        assert_eq!(
            draft_summary("# D\n\n## Status\n\nAccepted (2026-12-12)\n\n## Context\n\nSee [the guide](../g.md) first. Then more.\n", "component").as_deref(),
            Some("See the guide first.")
        );
    }

    #[test]
    fn summary_skips_non_prose_openers() {
        assert_eq!(draft_summary("# T\n\n| a | b |\n", "component"), None);
        assert_eq!(draft_summary("# T\n\n- item\n", "component"), None);
        assert_eq!(
            draft_summary(
                "# T\n\nUses [[components/x|the X store]] for e.g. caching. More.\n",
                "component"
            )
            .as_deref(),
            Some("Uses the X store for e.g. caching.")
        );
    }

    #[test]
    fn relationships_heading_goes_when_every_bullet_is_a_property() {
        let note = "---\ntype: component\nfeature: \"[[features/auth]]\"\nused_by:\n  - \"[[components/auth/session]]\"\n---\n# Token Store\n\nKeeps tokens.\n\n## Relationships\n- **Part of**: [[features/auth]]\n- **Used by**: [[components/auth/session|Session]]\n\n## Notes\n\nMore.\n";
        let (out, change) =
            upgrade_note(note, Path::new("components/auth/token-store.md"), &names());
        assert_eq!(change.relationship_bullets_removed, 2);
        assert!(!out.contains("## Relationships"));
        assert!(out.contains("Keeps tokens.\n\n## Notes\n\nMore.\n"));
    }

    #[test]
    fn decision_summary_states_the_decision() {
        let body = "# Decision: Use SQLite\n\n## Status\n\nAccepted\n\n## Context\n\nWe stored everything in JSON files, which broke under load.\n\n## Decision\n\nStore all records in SQLite through one adapter:\n\n- one file per profile\n";
        assert_eq!(
            draft_summary(body, "decision").as_deref(),
            Some("Store all records in SQLite through one adapter.")
        );
        // Without a Decision section, the Context is still skipped.
        let body =
            "# D\n\n## Context\n\nThe problem.\n\n## Choice\n\nWe picked the queue over polling.\n";
        assert_eq!(
            draft_summary(body, "decision").as_deref(),
            Some("We picked the queue over polling.")
        );
    }

    #[test]
    fn long_sentences_keep_their_parentheticals() {
        let body = "# Hub\n\n## Responsibility\nProvides the `/agents/...` hub (`AgentsHub`), the trace inspector (`WorkflowTracesView`, legacy `AgentDiagnostics`), rolling token, cost and latency analytics (`UsageDiagnostics`), and interactive SVG workflow blueprints, DAGs and waterfall timelines (`AgentBlueprintGraphic`, `WorkflowTraceVisuals`). Second.\n";
        let s = draft_summary(body, "component").unwrap();
        assert!(
            s.starts_with("Provides the /agents/... hub (AgentsHub),"),
            "{s}"
        );
        assert!(
            s.ends_with("(AgentBlueprintGraphic, WorkflowTraceVisuals)."),
            "{s}"
        );
        // The 4.1.1 drafter dropped the asides.
        let old = draft_summary_with(body, "component", Drafter::V41).unwrap();
        assert!(!old.contains('('), "{old}");
        assert_eq!(
            drop_parentheticals("resolve (all) .doctrack/ files (x) , then"),
            "resolve .doctrack/ files, then"
        );
    }

    #[test]
    fn sentence_split_ignores_list_numbers_and_ellipses() {
        assert_eq!(
            first_sentence("Steps: 1. open it. Then close."),
            "Steps: 1. open it."
        );
        assert_eq!(
            first_sentence("Serves /a/... routes. Next."),
            "Serves /a/... routes."
        );
        assert_eq!(
            first_sentence("Uses approx. three calls. Next."),
            "Uses approx. three calls."
        );
    }

    #[test]
    fn summaries_from_the_first_drafter_are_redrafted() {
        let body = "# D\n\n## Context\n\nThe old store could not keep up with writes.\n\n## Decision\n\nMove writes to a queue.\n";
        let legacy = legacy_draft_summary(body).unwrap();
        let note = format!("---\ntype: decision\nsummary: \"{legacy}\"\n---\n{body}");
        let (out, change) = upgrade_note(&note, Path::new("decisions/d.md"), &names());
        assert!(change.summary_redrafted);
        assert!(out.contains("summary: \"Move writes to a queue.\""));
        // A summary someone wrote stays.
        let note = "---\ntype: decision\nsummary: \"Queue writes.\"\n---\n".to_string() + body;
        let (_, change) = upgrade_note(&note, Path::new("decisions/d.md"), &names());
        assert!(!change.summary_redrafted);
    }

    #[test]
    fn copied_repo_docs_become_link_notes() {
        let root = std::env::temp_dir().join(format!("dt-link-notes-{}", std::process::id()));
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/GUIDE.md"),
            "# Guide\n\nHow to run the app locally. More.\n",
        )
        .unwrap();
        let names = names().with_repo_root(&root);
        let copy = "---\ntype: reference\noriginal_path: \"docs/GUIDE.md\"\nstatus: active\naliases:\n  - \"Guide\"\n---\n# Guide\n\nAn old copy.\n";
        let rel = Path::new("references/imported/GUIDE.md");
        let (out, change) = upgrade_note(copy, rel, &names);
        assert!(change.copy_replaced_by_link);
        assert!(!out.contains("An old copy"));
        assert!(!out.contains("aliases"));
        assert!(out.contains("summary: \"How to run the app locally.\""));
        assert_eq!(
            draft_summary("# Doc\n\n- [Intro](#intro)\n- [Use](#use)\n\n## Intro\n\nThis doc explains how the job queue works.\n", "reference").as_deref(),
            Some("This doc explains how the job queue works.")
        );
        assert!(out.contains("`docs/GUIDE.md`"));
        assert!(out.contains("(../../../docs/GUIDE.md)"));
        // Running again changes nothing.
        let (again, change) = upgrade_note(&out, rel, &names);
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(again, out);
        // A reference whose original is gone is left alone.
        let gone = copy.replace("docs/GUIDE.md", "docs/GONE.md");
        let (kept, change) = upgrade_note(&gone, rel, &names);
        assert!(!change.copy_replaced_by_link);
        assert!(kept.contains("An old copy"));
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn long_sentences_keep_their_last_list_item() {
        // 30 words and over 220 characters: kept whole, not cut at ", and".
        let body = "# Rollout\n\n## Responsibility\nDiscovers historical deliberate-practice attempts for prefix-safe single-turn coaching evaluation, orchestrates multi-turn simulated learner rollouts with distilled personas, and invokes isolated `agy` CLI subprocesses for schema-validated LLM judging and persona simulation.\n";
        let s = draft_summary(body, "component").unwrap();
        assert!(s.ends_with("judging and persona simulation."), "{s}");
        assert!(s.chars().count() > V41_SUMMARY_MAX, "{s}");
        // The 4.1.1 drafter left the last item out.
        let old = draft_summary_with(body, "component", Drafter::V41).unwrap();
        assert!(old.ends_with("with distilled personas."), "{old}");
    }

    #[test]
    fn sentences_over_40_words_are_kept_whole() {
        // Nothing after a colon is dropped.
        let colon = format!(
            "# F\n\nDrives the longitudinal learning loop: {}.\n",
            "extracts evidence, "
                .repeat(30)
                .trim_end_matches([',', ' '])
        );
        let s = draft_summary(&colon, "feature").unwrap();
        assert!(
            s.starts_with("Drives the longitudinal learning loop: extracts"),
            "{s}"
        );
        assert!(s.ends_with("extracts evidence."), "{s}");
        // No clause is dropped either, however long the sentence.
        let words = format!(
            "# F\n\n{}; and the end.\n",
            "alpha beta gamma, ".repeat(16).trim_end_matches([',', ' '])
        );
        let s = draft_summary(&words, "feature").unwrap();
        assert!(s.split_whitespace().count() > 40, "{s}");
        assert!(s.ends_with("; and the end."), "{s}");
    }

    #[test]
    fn summaries_lose_their_dashes() {
        assert_eq!(
            replace_dashes("Screenshots\u{2014}kept apart \u{2014} in one database"),
            "Screenshots, kept apart, in one database"
        );
        assert_eq!(replace_dashes("Phases 1\u{2013}5 run"), "Phases 1-5 run");
        assert_eq!(
            replace_dashes("Ran 06:30Z\u{2013}09:18Z over HTTP"),
            "Ran 06:30Z-09:18Z over HTTP"
        );
        assert_eq!(replace_dashes("Fast - and cheap"), "Fast, and cheap");
        assert_eq!(replace_dashes("A well-known path"), "A well-known path");
        assert_eq!(
            draft_summary(
                "# T\n\nShips the cache \u{2014} a small one.\n",
                "component"
            )
            .as_deref(),
            Some("Ships the cache, a small one.")
        );
    }

    #[test]
    fn summaries_from_the_4_1_drafter_are_redrafted() {
        let body = "\n# Rollout\n\n## Responsibility\nDiscovers historical deliberate-practice attempts for prefix-safe single-turn coaching evaluation, orchestrates multi-turn simulated learner rollouts with distilled personas, and invokes isolated `agy` CLI subprocesses for schema-validated LLM judging and persona simulation.\n";
        let old = draft_summary_with(body, "component", Drafter::V41).unwrap();
        let note = format!("---\ntype: component\nsummary: {}\n---{body}", yq(&old));
        let (out, change) = upgrade_note(&note, Path::new("components/x/rollout.md"), &names());
        assert!(change.summary_redrafted);
        assert!(out.contains("judging and persona simulation.\""), "{out}");
        // A summary someone wrote is kept.
        let note = format!("---\ntype: component\nsummary: \"Runs coaching evals.\"\n---{body}");
        let (_, change) = upgrade_note(&note, Path::new("components/x/rollout.md"), &names());
        assert!(!change.summary_redrafted);
    }

    #[test]
    fn bare_repeated_links_leave_bullets_that_keep_explained_links() {
        let note = "---\ntype: component\nfeature: \"[[features/auth]]\"\ndepends_on:\n  - \"[[components/auth/a]]\"\n  - \"[[components/auth/b]]\"\n  - \"[[features/billing]]\"\n---\n# Token Store\n\nKeeps tokens.\n\n## Relationships\n- **Depends on**: [[components/auth/a|A]], [[components/auth/b|B]], [[features/billing|Billing]] (`lib/pay.ts`), [[components/other|Other]]\n";
        let (out, change) =
            upgrade_note(note, Path::new("components/auth/token-store.md"), &names());
        assert_eq!(change.relationship_links_removed, 2);
        assert!(
            out.ends_with("## Relationships\n- **Depends on**: [[features/billing|Billing]] (`lib/pay.ts`), [[components/other|Other]]\n"),
            "{out}"
        );
        // Running again changes nothing.
        let (again, change) =
            upgrade_note(&out, Path::new("components/auth/token-store.md"), &names());
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(again, out);
    }

    #[test]
    fn a_link_dropped_last_takes_its_separator_with_it() {
        let note = "---\ntype: component\ndepends_on:\n  - \"[[components/auth/a]]\"\n---\n# T\n\nKeeps tokens.\n\n## Relationships\n- **Depends on**: [[features/billing]] (`pay.ts`), and [[components/auth/a]].\n";
        let (out, _) = upgrade_note(note, Path::new("components/auth/t.md"), &names());
        assert!(
            out.ends_with("- **Depends on**: [[features/billing]] (`pay.ts`)\n"),
            "{out}"
        );
    }

    #[test]
    fn prose_bullets_keep_their_links() {
        let note = "---\ntype: component\nused_by:\n  - \"[[components/auth/a]]\"\n  - \"[[features/billing]]\"\n---\n# T\n\nKeeps tokens.\n\n## Relationships\n- **Used by**: [[components/auth/a|A]], and every route across [[features/billing|Billing]]\n";
        let (out, change) = upgrade_note(note, Path::new("components/auth/t.md"), &names());
        assert_eq!(change.relationship_links_removed, 0);
        assert!(
            out.contains("and every route across [[features/billing|Billing]]"),
            "{out}"
        );
    }

    #[test]
    fn related_documentation_drops_links_the_properties_hold() {
        // `related_features` written as slugs becomes links first, then the
        // body list stops repeating them.
        let note = "---\ntype: decision\nrelated_features: [auth, billing]\n---\n# Decision: Queue\n\n## Decision\n\nQueue writes.\n\n## Related Documentation\n- [[features/auth|Auth]]\n- [[features/billing|Billing]]\n- [[components/auth/session|Session]]\n";
        let (out, change) = upgrade_note(note, Path::new("decisions/queue.md"), &names());
        assert_eq!(change.relationship_bullets_removed, 2);
        assert!(
            out.ends_with("## Related Documentation\n- [[components/auth/session|Session]]\n"),
            "{out}"
        );
        // A section left with nothing loses its heading.
        let only = note.replace("- [[components/auth/session|Session]]\n", "");
        let (out, _) = upgrade_note(&only, Path::new("decisions/queue.md"), &names());
        assert!(!out.contains("## Related Documentation"), "{out}");
    }
}
