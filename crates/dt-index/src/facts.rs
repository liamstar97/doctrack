//! Facts a merge must keep, and the coverage check that holds a merge or a
//! resolution to them.
//!
//! Prose can't be compared word by word, so the check works on the parts of a
//! note that can: headings, wikilinks, code references in backticks, table
//! rows, bullets and frontmatter list items such as `files`, `tags` and
//! `aliases`. Text inside a conflict block counts as present, because the
//! block keeps both versions.

use std::collections::BTreeSet;

use serde_yaml::Value;

use crate::conflict::parse_conflict_blocks;

/// Every fact in a note, as `kind:text` strings.
pub fn note_facts(content: &str) -> BTreeSet<String> {
    let mut facts = BTreeSet::new();
    let (frontmatter, body) = split(content);
    if let Some(fm) = frontmatter
        && let Ok(Value::Mapping(map)) = serde_yaml::from_str::<Value>(fm)
    {
        for (k, v) in &map {
            let (Some(key), Value::Sequence(items)) = (k.as_str(), v) else {
                continue;
            };
            for item in items {
                let text = match item {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                // `claude` is the v3 name of the `agent` audience, and the
                // merge driver and migrate rewrite it.
                let text = if key == "tags" && text == "doctrack/audience/claude" {
                    "doctrack/audience/agent".to_string()
                } else {
                    text
                };
                facts.insert(format!("{key}:{text}"));
            }
        }
    }
    body_facts(body, &mut facts);
    for block in parse_conflict_blocks(body) {
        for side in [&block.ours_text, &block.theirs_text] {
            if block.part.starts_with("field:") {
                field_facts(side, &mut facts);
            } else {
                body_facts(side, &mut facts);
            }
        }
    }
    facts
}

/// Facts in one side of a field block. The side is YAML (`key: value`). A
/// list's items count as `key:item`, as they do in frontmatter. A status
/// counts as its `doctrack/status/...` tag, because that is where the status
/// lives once the block is settled.
fn field_facts(side: &str, facts: &mut BTreeSet<String>) {
    let Ok(Value::Mapping(map)) = serde_yaml::from_str::<Value>(side) else {
        return;
    };
    for (k, v) in &map {
        let Some(key) = k.as_str() else { continue };
        match v {
            Value::Sequence(items) => {
                for item in items {
                    match item {
                        Value::String(s) => {
                            facts.insert(format!("{key}:{s}"));
                        }
                        Value::Number(n) => {
                            facts.insert(format!("{key}:{n}"));
                        }
                        _ => {}
                    }
                }
            }
            Value::String(s) if key == "status" => {
                facts.insert(format!("tags:doctrack/status/{s}"));
            }
            _ => {}
        }
    }
}

fn split(content: &str) -> (Option<&str>, &str) {
    let Some(rest) = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))
    else {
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

fn body_facts(body: &str, facts: &mut BTreeSet<String>) {
    let mut in_fence = false;
    for raw in body.lines() {
        let line = raw.trim_end();
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if t.starts_with('#') {
            let level = t.chars().take_while(|&c| c == '#').count();
            if level <= 6 && t[level..].starts_with(' ') {
                facts.insert(format!(
                    "heading:{}",
                    t[level..].trim().trim_end_matches('#').trim()
                ));
            }
        }
        if t.starts_with('|') && !is_separator_row(t) {
            facts.insert(format!("row:{}", normalize_row(t)));
        }
        if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            facts.insert(format!("bullet:{}", item.trim()));
        }
        for link in wikilinks(t) {
            facts.insert(format!("link:{link}"));
        }
        for code in code_spans(t) {
            facts.insert(format!("code:{code}"));
        }
    }
}

fn is_separator_row(t: &str) -> bool {
    t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// Cells trimmed and joined with ` | `, so spacing changes don't count.
pub fn normalize_row(t: &str) -> String {
    let inner = t.trim().trim_start_matches('|').trim_end_matches('|');
    inner
        .split('|')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Targets of `[[target]]`, `[[target|alias]]` and `[[target#heading]]`.
fn wikilinks(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        let inner = &after[..end];
        let target = inner
            .split(['|', '#'])
            .next()
            .unwrap_or("")
            .trim_end_matches('\\')
            .trim();
        if !target.is_empty() {
            out.push(target.to_string());
        }
        rest = &after[end + 2..];
    }
    out
}

fn code_spans(line: &str) -> Vec<String> {
    let parts: Vec<&str> = line.split('`').collect();
    // Odd pieces sit between backticks; the last one is unclosed when the
    // count of pieces is even.
    (1..parts.len().saturating_sub(1))
        .step_by(2)
        .map(|i| parts[i].trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Facts from either side that the result lost.
///
/// A fact is required when either side has it, unless it was in the base
/// and the other side deleted it, or `removed` names it. `removed` holds
/// facts an agent dropped on purpose, each with its reason recorded
/// elsewhere. Returns the missing facts, sorted.
pub fn missing_facts(
    base: Option<&str>,
    ours: &str,
    theirs: &str,
    result: &str,
    removed: &[String],
) -> Vec<String> {
    let b = base.map(note_facts).unwrap_or_default();
    let o = note_facts(ours);
    let t = note_facts(theirs);
    let r = note_facts(result);
    let mut missing = Vec::new();
    for fact in o.union(&t) {
        if r.contains(fact) || removed.iter().any(|x| x == fact) {
            continue;
        }
        let in_o = o.contains(fact);
        let in_t = t.contains(fact);
        let deleted_by_other = b.contains(fact) && (in_o != in_t);
        if !deleted_by_other {
            missing.push(fact.clone());
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntags:\n  - doctrack/type/feature\nfiles:\n  - src/a.rs\n---\n# Auth\n\n## Key Symbols\n\n| Symbol | File |\n|---|---|\n| `login` | src/a.rs |\n\n- See [[Session|sessions]] and `src/b.rs`.\n\n```\n- not a bullet [[nope]]\n```\n";

    #[test]
    fn collects_each_kind() {
        let f = note_facts(NOTE);
        for want in [
            "tags:doctrack/type/feature",
            "files:src/a.rs",
            "heading:Auth",
            "heading:Key Symbols",
            "row:Symbol | File",
            "row:`login` | src/a.rs",
            "code:login",
            "link:Session",
            "code:src/b.rs",
            "bullet:See [[Session|sessions]] and `src/b.rs`.",
        ] {
            assert!(f.contains(want), "missing {want}: {f:?}");
        }
        assert!(!f.iter().any(|x| x.contains("nope")));
        assert!(!f.iter().any(|x| x.starts_with("row:---")));
    }

    #[test]
    fn coverage_requires_additions_and_honors_deletions() {
        let base = "# N\n\n- old\n- shared\n";
        let ours = "# N\n\n- shared\n- ours new\n"; // deleted `old`
        let theirs = "# N\n\n- old\n- shared\n- theirs new\n";
        let good = "# N\n\n- shared\n- ours new\n- theirs new\n";
        assert!(missing_facts(Some(base), ours, theirs, good, &[]).is_empty());

        let dropped = "# N\n\n- shared\n- ours new\n";
        assert_eq!(
            missing_facts(Some(base), ours, theirs, dropped, &[]),
            vec!["bullet:theirs new".to_string()]
        );
        assert!(
            missing_facts(
                Some(base),
                ours,
                theirs,
                dropped,
                &["bullet:theirs new".to_string()]
            )
            .is_empty()
        );
    }

    #[test]
    fn facts_inside_conflict_blocks_count() {
        use crate::conflict::{ConflictSide, render_conflict_block};
        let ours = "# N\n\nOurs says `alpha`.\n";
        let theirs = "# N\n\nTheirs says `beta`.\n";
        let block = render_conflict_block(
            "c00000003",
            "section:N",
            &ConflictSide {
                label: "main".into(),
                commit: None,
                text: "Ours says `alpha`.\n".into(),
            },
            &ConflictSide {
                label: "feature".into(),
                commit: None,
                text: "Theirs says `beta`.\n".into(),
            },
        );
        let result = format!("# N\n\n{block}");
        assert!(missing_facts(None, ours, theirs, &result, &[]).is_empty());
    }

    #[test]
    fn a_status_block_side_counts_as_its_tag() {
        use crate::conflict::{ConflictSide, render_conflict_block};
        let fm = |status: &str| format!("---\ntags:\n  - doctrack/status/{status}\n---\n# N\n");
        let side = |label: &str, status: &str| ConflictSide {
            label: label.into(),
            commit: None,
            text: format!("status: {status}\n"),
        };
        let block = render_conflict_block(
            "c00000004",
            "field:status",
            &side("main", "deprecated"),
            &side("feature", "archived"),
        );
        // A flagged note keeps ours in the tags and both values in the block.
        let result = format!("{}{block}", fm("deprecated"));
        let missing = missing_facts(None, &fm("deprecated"), &fm("archived"), &result, &[]);
        assert!(missing.is_empty(), "{missing:?}");
    }
}
