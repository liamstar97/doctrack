use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_yaml::{Mapping, Value};

/// Result of running the Doctrack semantic Git merge driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeOutcome {
    pub had_conflicts: bool,
    pub used_fallback: bool,
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Entrypoint invoked by Git's custom merge driver (`%O %A %B [%P]`).
/// Merges `base` (`%O`), `ours` (`%A`), and `theirs` (`%B`), writing the merged
/// result back into `ours_path` (`%A`).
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

    let (merged, outcome) = merge_vault_note_contents(&base, &ours, &theirs, display_path)?;
    fs::write(ours_path, merged)
        .with_context(|| format!("writing merged output to {}", ours_path.display()))?;
    Ok(outcome)
}

/// Perform a semantic 3-way merge of a `.doctrack/*.md` note in memory,
/// merging YAML frontmatter semantically and 3-way merging the Markdown body.
/// Falls back to standard `git merge-file` on malformed/conflicting frontmatter.
pub fn merge_vault_note_contents(
    base: &str,
    ours: &str,
    theirs: &str,
    display_path: Option<&str>,
) -> Result<(String, MergeOutcome)> {
    let parsed_base = split_frontmatter(base);
    let parsed_ours = split_frontmatter(ours);
    let parsed_theirs = split_frontmatter(theirs);

    let (Some((ours_fm_raw, ours_body)), Some((theirs_fm_raw, theirs_body))) =
        (parsed_ours, parsed_theirs)
    else {
        return git_merge_file_raw(base, ours, theirs, display_path);
    };

    let (base_map, base_body) = match parsed_base {
        Some((raw, body)) => match parse_yaml_mapping(raw) {
            Some(map) => (map, body),
            None => return git_merge_file_raw(base, ours, theirs, display_path),
        },
        None => {
            if !base.trim().is_empty() {
                return git_merge_file_raw(base, ours, theirs, display_path);
            }
            (Mapping::new(), "")
        }
    };

    let Some(ours_map) = parse_yaml_mapping(ours_fm_raw) else {
        return git_merge_file_raw(base, ours, theirs, display_path);
    };
    let Some(theirs_map) = parse_yaml_mapping(theirs_fm_raw) else {
        return git_merge_file_raw(base, ours, theirs, display_path);
    };

    let Some(merged_fm) = merge_frontmatter_mappings(&base_map, &ours_map, &theirs_map) else {
        return git_merge_file_raw(base, ours, theirs, display_path);
    };

    let (merged_body, body_conflicts) = merge_body_3way(
        base_body,
        ours_body,
        theirs_body,
        display_path.unwrap_or("note.md"),
    )?;

    let yaml_block = format_frontmatter_yaml(&merged_fm);
    let mut out = String::with_capacity(yaml_block.len() + merged_body.len() + 16);
    out.push_str("---\n");
    out.push_str(&yaml_block);
    out.push_str("---\n");
    out.push_str(&merged_body);

    Ok((
        out,
        MergeOutcome {
            had_conflicts: body_conflicts,
            used_fallback: false,
        },
    ))
}

fn split_frontmatter(content: &str) -> Option<(&str, &str)> {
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

fn parse_yaml_mapping(raw: &str) -> Option<Mapping> {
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

fn merge_frontmatter_mappings(base: &Mapping, ours: &Mapping, theirs: &Mapping) -> Option<Mapping> {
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
    for key in ordered_keys {
        let b = base.get(&key);
        let o = ours.get(&key);
        let t = theirs.get(&key);
        let key_str = key.as_str().unwrap_or("");

        let resolved: Option<Value> = match key_str {
            "doctrack_version" => resolve_semver_field(b, o, t)?,
            "last_updated" => resolve_date_field(b, o, t)?,
            "tags" => resolve_string_list_field(b, o, t, normalize_tag)?,
            "files" | "related_features" | "implementors" | "consumers" => {
                resolve_string_list_field(b, o, t, |s| s.to_string())?
            }
            _ => {
                if let Some(seq_res) = try_resolve_any_string_list(b, o, t, |s| s.to_string()) {
                    seq_res
                } else {
                    resolve_3way_value(b, o, t)?
                }
            }
        };

        if let Some(val) = resolved {
            merged.insert(key, val);
        }
    }

    Some(merged)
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

fn format_frontmatter_yaml(map: &Mapping) -> String {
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

fn merge_body_3way(base: &str, ours: &str, theirs: &str, label: &str) -> Result<(String, bool)> {
    if ours == theirs {
        return Ok((ours.to_string(), false));
    }
    if ours == base {
        return Ok((theirs.to_string(), false));
    }
    if theirs == base {
        return Ok((ours.to_string(), false));
    }

    let (merged, outcome) = git_merge_file_raw(base, ours, theirs, Some(label))?;
    Ok((merged, outcome.had_conflicts))
}

fn git_merge_file_raw(
    base: &str,
    ours: &str,
    theirs: &str,
    display_path: Option<&str>,
) -> Result<(String, MergeOutcome)> {
    let unique = format!(
        "doctrack-merge-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let tmp_dir = std::env::temp_dir().join(unique);
    fs::create_dir_all(&tmp_dir)?;
    let _guard = TempDirGuard(tmp_dir.clone());

    let ours_p = tmp_dir.join("ours.md");
    let base_p = tmp_dir.join("base.md");
    let theirs_p = tmp_dir.join("theirs.md");
    fs::write(&ours_p, ours)?;
    fs::write(&base_p, base)?;
    fs::write(&theirs_p, theirs)?;

    let ours_label = display_path.unwrap_or("ours");
    let output = Command::new("git")
        .args([
            "merge-file",
            "-p",
            "-L",
            ours_label,
            "-L",
            "base",
            "-L",
            "theirs",
        ])
        .arg(&ours_p)
        .arg(&base_p)
        .arg(&theirs_p)
        .output()
        .context("running `git merge-file`")?;

    let code = output.status.code().unwrap_or(-1);
    if !(0..=127).contains(&code) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("`git merge-file` failed (exit {code}): {}", stderr.trim());
    }

    let merged = String::from_utf8(output.stdout).context("non-UTF8 output from git merge-file")?;
    Ok((
        merged,
        MergeOutcome {
            had_conflicts: code > 0,
            used_fallback: true,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_frontmatter_and_non_overlapping_body_merge_cleanly() {
        let base = "\
---
feature: auth
type: feature
doctrack_version: \"3.0.0\"
files:
  - src/a.rs
  - src/b.rs
last_updated: \"2026-12-01\"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/claude
---
# Auth

## Section A

Original A.

## Section B

Original B.
";

        // Main migrated to v4, removed src/b.rs, added src/c.rs, updated Section A
        let ours = "\
---
feature: auth
type: feature
doctrack_version: \"4.0.0\"
files:
  - src/a.rs
  - src/c.rs
last_updated: \"2026-12-09\"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
---
# Auth

## Section A

Updated A on main.

## Section B

Original B.
";

        // Outdated branch kept v3 claude tag, added src/d.rs, newer date, updated Section B
        let theirs = "\
---
feature: auth
type: feature
doctrack_version: \"3.0.0\"
files:
  - src/a.rs
  - src/b.rs
  - src/d.rs
last_updated: \"2026-12-10\"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/claude
  - doctrack/package/core
---
# Auth

## Section A

Original A.

## Section B

Updated B on feature branch.
";

        let (merged, outcome) =
            merge_vault_note_contents(base, ours, theirs, Some("features/auth.md")).unwrap();
        assert!(!outcome.had_conflicts);
        assert!(!outcome.used_fallback);

        // Frontmatter checks
        assert!(merged.contains("doctrack_version: \"4.0.0\""));
        assert!(merged.contains("last_updated: \"2026-12-10\""));
        assert!(merged.contains("  - doctrack/audience/agent"));
        assert!(!merged.contains("doctrack/audience/claude"));
        assert!(merged.contains("  - doctrack/package/core"));
        // src/b.rs was deleted on ours, src/c.rs added on ours, src/d.rs added on theirs
        assert!(merged.contains("  - src/a.rs"));
        assert!(!merged.contains("  - src/b.rs"));
        assert!(merged.contains("  - src/c.rs"));
        assert!(merged.contains("  - src/d.rs"));

        // Body checks
        assert!(merged.contains("Updated A on main."));
        assert!(merged.contains("Updated B on feature branch."));

        // Round-trip parse with dt-index & serde_yaml
        let roundtrip_dir =
            std::env::temp_dir().join(format!("doctrack-merge-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&roundtrip_dir);
        fs::create_dir_all(&roundtrip_dir).unwrap();
        let _rt_guard = TempDirGuard(roundtrip_dir.clone());
        let note_file = roundtrip_dir.join("auth.md");
        fs::write(&note_file, &merged).unwrap();
        let parsed = dt_index::vault::parse_note(&note_file).unwrap();
        assert_eq!(
            parsed.frontmatter.last_updated.as_deref(),
            Some("2026-12-10")
        );
        assert_eq!(
            parsed.frontmatter.files,
            vec!["src/a.rs", "src/c.rs", "src/d.rs"]
        );
        let (fm_yaml, _) = split_frontmatter(&merged).unwrap();
        let yaml_map = parse_yaml_mapping(fm_yaml).unwrap();
        assert_eq!(
            yaml_map.get(Value::String("doctrack_version".to_string())),
            Some(&Value::String("4.0.0".to_string()))
        );
    }

    #[test]
    fn conflicting_body_keeps_clean_frontmatter_and_marks_only_body() {
        let base = "\
---
feature: auth
type: feature
doctrack_version: \"3.0.0\"
last_updated: \"2026-12-01\"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/claude
---
# Auth

Original line.
";
        let ours = base
            .replace("3.0.0", "4.0.0")
            .replace("2026-12-01", "2026-12-09")
            .replace("doctrack/audience/claude", "doctrack/audience/agent")
            .replace("Original line.", "Ours line.");
        let theirs = base
            .replace("2026-12-01", "2026-12-10")
            .replace("Original line.", "Theirs line.");

        let (merged, outcome) =
            merge_vault_note_contents(base, &ours, &theirs, Some("features/auth.md")).unwrap();
        assert!(outcome.had_conflicts);
        assert!(!outcome.used_fallback);

        let (fm, body) = split_frontmatter(&merged).unwrap();
        assert!(!fm.contains("<<<<<<<"));
        assert!(fm.contains("doctrack_version: \"4.0.0\""));
        assert!(fm.contains("last_updated: \"2026-12-10\""));
        assert!(fm.contains("doctrack/audience/agent"));
        assert!(body.contains("<<<<<<<"));
        assert!(body.contains("Ours line."));
        assert!(body.contains("Theirs line."));
    }

    #[test]
    fn conflicting_scalar_frontmatter_falls_back_safely() {
        let base = "\
---
feature: auth
type: feature
status: active
---
# Auth
";
        let ours = base.replace("status: active", "status: deprecated");
        let theirs = base.replace("status: active", "status: draft");

        let (merged, outcome) =
            merge_vault_note_contents(base, &ours, &theirs, Some("features/auth.md")).unwrap();
        assert!(outcome.had_conflicts);
        assert!(outcome.used_fallback);
        assert!(merged.contains("<<<<<<<"));
        assert!(merged.contains("status: deprecated"));
        assert!(merged.contains("status: draft"));
    }
}
