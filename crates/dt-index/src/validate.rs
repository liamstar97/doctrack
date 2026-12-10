use std::path::Path;

use serde::Serialize;

use crate::index::{Index, WikilinkResolution};

/// Severity of a validation finding on a vault note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Error,
    Warning,
}

/// Machine-readable category for a validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    StaleFileRef,
    AmbiguousFileRef,
    StaleLineRef,
    BrokenWikilink,
    AmbiguousWikilink,
    MissingTagCategory,
    StrayTag,
    MermaidWikilink,
    MermaidHexColor,
}

/// Single validation issue discovered in a vault note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationIssue {
    pub severity: IssueSeverity,
    pub kind: IssueKind,
    pub message: String,
}

/// Validation report for a single vault note.
#[derive(Debug, Clone, Serialize)]
pub struct NoteValidation {
    pub note: String,
    pub issues: Vec<ValidationIssue>,
    pub resolved_file_refs: usize,
    pub wikilinks: usize,
}

impl NoteValidation {
    /// True if any issue is an `Error`.
    pub fn has_errors(&self) -> bool {
        self.issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error)
    }

    /// True if any issue (`Error` or `Warning`) is present.
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty()
    }
}

/// Validate a single note against the index (file refs, wikilinks, tags, Mermaid hygiene).
pub fn validate_note(index: &Index, note_path: &Path) -> Option<NoteValidation> {
    let vault_note = index.vault_notes.get(note_path)?;
    let rel_note = note_path
        .strip_prefix(&index.vault_root)
        .unwrap_or(note_path)
        .to_string_lossy()
        .replace('\\', "/");

    let mut issues = Vec::new();
    let mut resolved_file_refs = 0usize;

    for file_ref in &vault_note.file_refs {
        let paths = index.resolve_file_ref(file_ref);
        if paths.is_empty() {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Error,
                kind: IssueKind::StaleFileRef,
                message: format!("STALE: `{}` not found in project", file_ref.path.display()),
            });
        } else if paths.len() > 1 {
            let locations: Vec<_> = paths
                .iter()
                .map(|p| {
                    p.strip_prefix(&index.root)
                        .unwrap_or(p)
                        .display()
                        .to_string()
                })
                .collect();
            issues.push(ValidationIssue {
                severity: IssueSeverity::Warning,
                kind: IssueKind::AmbiguousFileRef,
                message: format!(
                    "AMBIGUOUS: `{}` resolves to {} files ({})",
                    file_ref.path.display(),
                    paths.len(),
                    locations.join(", ")
                ),
            });
        } else {
            resolved_file_refs += 1;
            if let Some(line) = file_ref.line
                && let Ok(content) = std::fs::read_to_string(&paths[0])
            {
                let line_count = content.lines().count() as u32;
                if line > line_count {
                    issues.push(ValidationIssue {
                        severity: IssueSeverity::Error,
                        kind: IssueKind::StaleLineRef,
                        message: format!(
                            "STALE LINE: `{}:{}` — file only has {} lines",
                            file_ref.path.display(),
                            line,
                            line_count
                        ),
                    });
                }
            }
        }
    }

    for link in &vault_note.wikilinks {
        match index.resolve_wikilink(link) {
            WikilinkResolution::Resolved(_) => {}
            WikilinkResolution::Ambiguous(paths) => {
                let candidates: Vec<_> = paths
                    .iter()
                    .map(|p| {
                        p.strip_prefix(&index.vault_root)
                            .unwrap_or(p)
                            .display()
                            .to_string()
                    })
                    .collect();
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::AmbiguousWikilink,
                    message: format!(
                        "AMBIGUOUS WIKILINK: [[{link}]] resolves to {} notes ({})",
                        paths.len(),
                        candidates.join(", ")
                    ),
                });
            }
            WikilinkResolution::Broken => {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Error,
                    kind: IssueKind::BrokenWikilink,
                    message: format!("BROKEN WIKILINK: [[{link}]]"),
                });
            }
        }
    }

    check_tags(&vault_note.frontmatter.tags, &mut issues);
    check_mermaid(&vault_note.body, &mut issues);

    Some(NoteValidation {
        note: rel_note,
        issues,
        resolved_file_refs,
        wikilinks: vault_note.wikilinks.len(),
    })
}

/// Validate every note currently indexed in the vault, sorted by vault-relative path.
pub fn validate_vault(index: &Index) -> Vec<NoteValidation> {
    let mut paths: Vec<_> = index
        .vault_notes
        .iter()
        .map(|entry| entry.key().clone())
        .collect();
    paths.sort();

    paths
        .iter()
        .filter_map(|p| validate_note(index, p))
        .collect()
}

fn check_tags(tags: &[String], issues: &mut Vec<ValidationIssue>) {
    let mut has_type = false;
    let mut has_status = false;
    let mut has_audience = false;

    for tag in tags {
        if !tag.starts_with("doctrack/") {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Warning,
                kind: IssueKind::StrayTag,
                message: format!("STRAY TAG: `{tag}` is outside the `doctrack/` taxonomy"),
            });
            continue;
        }

        if tag.starts_with("doctrack/type/") {
            has_type = true;
        } else if tag.starts_with("doctrack/status/") {
            has_status = true;
        } else if let Some(audience) = tag.strip_prefix("doctrack/audience/") {
            // Accept both v4 `agent` and legacy `claude`, plus `human` and `machine`.
            if matches!(audience, "agent" | "claude" | "human" | "machine") {
                has_audience = true;
            } else {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    kind: IssueKind::StrayTag,
                    message: format!(
                        "STRAY TAG: `{tag}` — expected doctrack/audience/{{agent|human|machine}}"
                    ),
                });
            }
        }
    }

    let mut missing = Vec::new();
    if !has_type {
        missing.push("type");
    }
    if !has_status {
        missing.push("status");
    }
    if !has_audience {
        missing.push("audience");
    }
    if !missing.is_empty() {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MissingTagCategory,
            message: format!(
                "MISSING TAXONOMY: missing `doctrack/` tag categories: {}",
                missing.join(", ")
            ),
        });
    }
}

fn check_mermaid(body: &str, issues: &mut Vec<ValidationIssue>) {
    let mut in_mermaid = false;
    let mut has_wikilink = false;
    let mut has_hex_color = false;

    for line in body.lines() {
        let trimmed = line.trim();
        if !in_mermaid {
            if trimmed.starts_with("```mermaid") {
                in_mermaid = true;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            in_mermaid = false;
            continue;
        }

        if line.contains("[[") && line.contains("]]") {
            has_wikilink = true;
        }
        if contains_hex_color(line) {
            has_hex_color = true;
        }
    }

    if has_wikilink {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MermaidWikilink,
            message: "MERMAID WIKILINK: `[[...]]` inside Mermaid block — use `class Node internal-link;` instead".to_string(),
        });
    }

    if has_hex_color {
        issues.push(ValidationIssue {
            severity: IssueSeverity::Warning,
            kind: IssueKind::MermaidHexColor,
            message: "MERMAID HEX COLOR: `#hex` color inside Mermaid block creates spurious Obsidian tags".to_string(),
        });
    }
}

fn contains_hex_color(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            let prev_is_alnum = i > 0 && bytes[i - 1].is_ascii_alphanumeric();
            if !prev_is_alnum {
                let mut len = 0usize;
                while i + 1 + len < bytes.len() && bytes[i + 1 + len].is_ascii_hexdigit() {
                    len += 1;
                }
                let next_is_alnum = i + 1 + len < bytes.len()
                    && (bytes[i + 1 + len].is_ascii_alphanumeric() || bytes[i + 1 + len] == b'_');
                if matches!(len, 3 | 4 | 6 | 8) && !next_is_alnum {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}
