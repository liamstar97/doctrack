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
        Self { paths, names }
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
        }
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
    //    no other note already goes by that name.
    if !has("aliases") {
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
        && let Some(s) = draft_summary(body)
    {
        additions.push(format!("summary: {}", yq(&s)));
        change.summary_added = true;
    }

    if change.is_empty() {
        return (content.to_string(), change);
    }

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
    // `content[fm_end..]` starts with "\n---"; skip its leading newline since we added one.
    out.push_str(&content[fm_end + 1..]);
    (out, change)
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

/// First sentence of the first prose paragraph, with Markdown markup removed,
/// capped at about 200 characters. `None` when the note opens with a table,
/// list, callout or other non-prose block.
pub fn draft_summary(body: &str) -> Option<String> {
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
    let sentence = first_sentence(&text);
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

fn first_sentence(s: &str) -> &str {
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
        // Body untouched.
        let body_before = COMPONENT.split_once("\n---\n").unwrap().1;
        let body_after = out.split_once("\n---\n").unwrap().1;
        assert_eq!(body_before, body_after);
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
            draft_summary("# D\n\n## Status\n\nAccepted (2026-12-12)\n\n## Context\n\nSee [the guide](../g.md) first. Then more.\n").as_deref(),
            Some("See the guide first.")
        );
    }

    #[test]
    fn summary_skips_non_prose_openers() {
        assert_eq!(draft_summary("# T\n\n| a | b |\n"), None);
        assert_eq!(draft_summary("# T\n\n- item\n"), None);
        assert_eq!(
            draft_summary("# T\n\nUses [[components/x|the X store]] for e.g. caching. More.\n")
                .as_deref(),
            Some("Uses the X store for e.g. caching.")
        );
    }
}
