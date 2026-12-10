use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

/// Target coding harness or VCS hook system for `doctrack setup-hooks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookTarget {
    Auto,
    Claude,
    Gemini,
    Cursor,
    Codex,
    Copilot,
    Git,
}

impl HookTarget {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "claude" | "claude-code" => Ok(Self::Claude),
            "gemini" | "gemini-cli" => Ok(Self::Gemini),
            "cursor" => Ok(Self::Cursor),
            "codex" => Ok(Self::Codex),
            "copilot" | "github" => Ok(Self::Copilot),
            "git" | "pre-commit" => Ok(Self::Git),
            other => bail!(
                "unknown hook target `{other}` (expected: auto, claude, gemini, cursor, codex, copilot, git)"
            ),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::Cursor => "cursor",
            Self::Codex => "codex",
            Self::Copilot => "copilot",
            Self::Git => "git",
        }
    }
}

/// Summary of one installed/updated hook target.
#[derive(Debug, Clone, Serialize)]
pub struct InstalledHook {
    pub target: String,
    pub path: String,
    pub action: String,
}

/// Result returned by `doctrack setup-hooks`.
#[derive(Debug, Clone, Serialize)]
pub struct SetupHooksReport {
    pub requested: String,
    pub installed: Vec<InstalledHook>,
    pub notes: Vec<String>,
}

/// Shell command used by `SessionStart` hooks.
const SESSION_COVERAGE_CMD: &str =
    "if [ -d .doctrack ]; then DOCTRACK_ROOT=\"$(pwd)\" doctrack coverage 2>/dev/null; fi";

/// Shell command extracting a written/edited `.doctrack/*.md` path from stdin JSON
/// and running `doctrack validate`.
const STDIN_VALIDATE_CMD: &str = r#"FILE=$(python3 -c 'import json,sys
try:
    d=json.load(sys.stdin)
except Exception:
    sys.exit(0)
ti=d.get("tool_input") or d
p=ti.get("file_path") or ti.get("path") or d.get("file_path") or ""
print(p)' 2>/dev/null); case "$FILE" in */.doctrack/*.md|.doctrack/*.md) case "$FILE" in */.obsidian/*|*/.cache/*|*/.trash/*) ;; *) DOCTRACK_ROOT="$(pwd)" doctrack validate "${FILE#*.doctrack/}" 2>/dev/null || true ;; esac ;; esac"#;

const GIT_MARKER_START: &str = "# >>> doctrack pre-commit >>>";
const GIT_MARKER_END: &str = "# <<< doctrack pre-commit <<<";
const GIT_PRE_MERGE_START: &str = "# >>> doctrack pre-merge-commit >>>";
const GIT_PRE_MERGE_END: &str = "# <<< doctrack pre-merge-commit <<<";

/// Install or upgrade doctrack lifecycle hooks for the selected harness target(s).
pub fn setup_hooks(root: &Path, target: HookTarget) -> Result<SetupHooksReport> {
    let mut installed = Vec::new();
    let mut notes = Vec::new();

    let targets: Vec<HookTarget> = match target {
        HookTarget::Auto => detect_targets(root),
        explicit => vec![explicit],
    };

    if targets.is_empty() {
        notes.push(
            "No harness directory (.claude, .gemini, .cursor, .codex, .github/hooks) or .git repo detected. \
             Pass an explicit target: doctrack setup-hooks <claude|gemini|cursor|codex|copilot|git>."
                .to_string(),
        );
        return Ok(SetupHooksReport {
            requested: target.as_str().to_string(),
            installed,
            notes,
        });
    }

    for t in targets {
        match t {
            HookTarget::Claude => installed.push(install_claude_hooks(root)?),
            HookTarget::Gemini => installed.push(install_gemini_hooks(root)?),
            HookTarget::Cursor => installed.push(install_cursor_hooks(root)?),
            HookTarget::Codex => installed.push(install_codex_hooks(root)?),
            HookTarget::Copilot => installed.push(install_copilot_hooks(root)?),
            HookTarget::Git => install_git_hooks(root, &mut installed, &mut notes)?,
            HookTarget::Auto => {}
        }
    }

    Ok(SetupHooksReport {
        requested: target.as_str().to_string(),
        installed,
        notes,
    })
}

fn detect_targets(root: &Path) -> Vec<HookTarget> {
    let mut detected = Vec::new();
    if root.join(".claude").is_dir() {
        detected.push(HookTarget::Claude);
    }
    if root.join(".gemini").is_dir() {
        detected.push(HookTarget::Gemini);
    }
    if root.join(".cursor").is_dir() {
        detected.push(HookTarget::Cursor);
    }
    if root.join(".codex").is_dir() {
        detected.push(HookTarget::Codex);
    }
    if root.join(".github").join("hooks").is_dir() {
        detected.push(HookTarget::Copilot);
    }
    if detected.is_empty() && resolve_git_dir(root).is_some() {
        detected.push(HookTarget::Git);
    }
    detected
}

pub fn format_setup_hooks(r: &SetupHooksReport) -> String {
    let mut out = String::new();
    if r.installed.is_empty() {
        out.push_str("No hooks installed.");
    } else {
        out.push_str("Doctrack hooks configured:\n");
        for item in &r.installed {
            out.push_str(&format!(
                "  - [{}] {} ({})\n",
                item.target, item.path, item.action
            ));
        }
    }
    for note in &r.notes {
        out.push_str(&format!("\nNote: {note}"));
    }
    out
}

/// Check whether `.claude/settings.json` contains legacy v3 (`doctrack-mcp` / `mcp__obsidian__`) hooks.
pub fn has_legacy_claude_hooks(root: &Path) -> bool {
    let path = root.join(".claude").join("settings.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    raw.contains("doctrack-mcp") || raw.contains("mcp__obsidian__")
}

/// Install or upgrade Claude Code hooks in `.claude/settings.json`.
pub fn install_claude_hooks(root: &Path) -> Result<InstalledHook> {
    let path = root.join(".claude").join("settings.json");
    let session_hook = serde_json::json!({
        "hooks": [{
            "type": "command",
            "command": SESSION_COVERAGE_CMD,
            "statusMessage": "Doctrack: checking vault..."
        }]
    });
    let post_hook = serde_json::json!({
        "matcher": "Write|Edit|MultiEdit",
        "hooks": [{
            "type": "command",
            "command": STDIN_VALIDATE_CMD,
            "statusMessage": "Doctrack: validating note..."
        }]
    });

    let action = merge_json_hooks_file(
        &path,
        &[("SessionStart", session_hook), ("PostToolUse", post_hook)],
        None,
    )?;

    Ok(InstalledHook {
        target: "claude".to_string(),
        path: rel_display(root, &path),
        action,
    })
}

fn install_gemini_hooks(root: &Path) -> Result<InstalledHook> {
    let path = root.join(".gemini").join("settings.json");
    let session_hook = serde_json::json!({
        "matcher": "startup",
        "hooks": [{
            "name": "doctrack-coverage",
            "type": "command",
            "command": SESSION_COVERAGE_CMD
        }]
    });
    let after_tool = serde_json::json!({
        "matcher": "write_file|replace",
        "hooks": [{
            "name": "doctrack-validate",
            "type": "command",
            "command": STDIN_VALIDATE_CMD
        }]
    });

    let action = merge_json_hooks_file(
        &path,
        &[("SessionStart", session_hook), ("AfterTool", after_tool)],
        None,
    )?;

    Ok(InstalledHook {
        target: "gemini".to_string(),
        path: rel_display(root, &path),
        action,
    })
}

fn install_cursor_hooks(root: &Path) -> Result<InstalledHook> {
    let path = root.join(".cursor").join("hooks.json");
    let after_edit = serde_json::json!({
        "command": STDIN_VALIDATE_CMD
    });

    let action = merge_json_hooks_file(
        &path,
        &[("afterFileEdit", after_edit)],
        Some(("version", serde_json::json!(1))),
    )?;

    Ok(InstalledHook {
        target: "cursor".to_string(),
        path: rel_display(root, &path),
        action,
    })
}

fn install_codex_hooks(root: &Path) -> Result<InstalledHook> {
    let path = root.join(".codex").join("hooks.json");
    let session_hook = serde_json::json!({
        "handlers": [{
            "type": "command",
            "command": SESSION_COVERAGE_CMD
        }]
    });
    let post_hook = serde_json::json!({
        "matcher": { "tool_name": "apply_patch|write_file" },
        "handlers": [{
            "type": "command",
            "command": STDIN_VALIDATE_CMD
        }]
    });

    let action = merge_json_hooks_file(
        &path,
        &[("SessionStart", session_hook), ("PostToolUse", post_hook)],
        None,
    )?;

    Ok(InstalledHook {
        target: "codex".to_string(),
        path: rel_display(root, &path),
        action,
    })
}

fn install_copilot_hooks(root: &Path) -> Result<InstalledHook> {
    let path = root.join(".github").join("hooks").join("doctrack.json");
    let session_hook = serde_json::json!({
        "hooks": [{
            "type": "command",
            "command": SESSION_COVERAGE_CMD
        }]
    });
    let post_hook = serde_json::json!({
        "matcher": "edit|create",
        "hooks": [{
            "type": "command",
            "command": STDIN_VALIDATE_CMD
        }]
    });

    let action = merge_json_hooks_file(
        &path,
        &[("SessionStart", session_hook), ("PostToolUse", post_hook)],
        None,
    )?;

    Ok(InstalledHook {
        target: "copilot".to_string(),
        path: rel_display(root, &path),
        action,
    })
}

fn install_git_hooks(
    root: &Path,
    installed: &mut Vec<InstalledHook>,
    notes: &mut Vec<String>,
) -> Result<()> {
    let git_dir = resolve_git_dir(root)
        .ok_or_else(|| anyhow::anyhow!("no .git directory found at {}", root.display()))?;
    let hooks_dir = git_dir.join("hooks");
    std::fs::create_dir_all(&hooks_dir)?;

    let pre_commit_block = format!(
        "{GIT_MARKER_START}\n\
         if [ -d .doctrack ] && git diff --cached --name-only | grep -q '^\\.doctrack/'; then\n  \
           DOCTRACK_ROOT=\"$(pwd)\" doctrack validate --all\n\
         fi\n\
         {GIT_MARKER_END}"
    );
    let (pre_action, pre_path) = upsert_shell_hook(
        &hooks_dir.join("pre-commit"),
        GIT_MARKER_START,
        GIT_MARKER_END,
        &pre_commit_block,
    )?;
    installed.push(InstalledHook {
        target: "git".to_string(),
        path: rel_display(root, &pre_path),
        action: pre_action,
    });

    let pre_merge_block = format!(
        "{GIT_PRE_MERGE_START}\n\
         if [ -d .doctrack ]; then\n  \
           if git diff --cached --name-only | grep -q '^\\.doctrack/'; then\n    \
             DOCTRACK_ROOT=\"$(pwd)\" doctrack validate --all\n  \
           fi\n  \
           DOCTRACK_ROOT=\"$(pwd)\" doctrack migrate --check >/dev/null 2>&1 || echo \"Doctrack: merged branch introduced legacy v2/v3 notes — run 'doctrack migrate --vault-only' to normalize.\"\n\
         fi\n\
         {GIT_PRE_MERGE_END}"
    );
    let (merge_action, merge_path) = upsert_shell_hook(
        &hooks_dir.join("pre-merge-commit"),
        GIT_PRE_MERGE_START,
        GIT_PRE_MERGE_END,
        &pre_merge_block,
    )?;
    installed.push(InstalledHook {
        target: "git-pre-merge".to_string(),
        path: rel_display(root, &merge_path),
        action: merge_action,
    });

    if root.join(".doctrack").is_dir() {
        let attr_action = upsert_vault_gitattributes(root)?;
        installed.push(InstalledHook {
            target: "gitattributes".to_string(),
            path: ".doctrack/.gitattributes".to_string(),
            action: attr_action,
        });
    }

    if is_real_git_repo(root) {
        configure_git_merge_driver(root)?;
        installed.push(InstalledHook {
            target: "git-merge-driver".to_string(),
            path: ".git/config".to_string(),
            action: "configured".to_string(),
        });
    } else {
        notes.push(
            "Skipped configuring git merge driver in .git/config (not an initialized git repository)."
                .to_string(),
        );
    }

    Ok(())
}

fn upsert_shell_hook(
    hook_path: &Path,
    marker_start: &str,
    marker_end: &str,
    block: &str,
) -> Result<(String, PathBuf)> {
    let (new_content, action) = if hook_path.exists() {
        let existing = std::fs::read_to_string(hook_path)?;
        if let Some(start) = existing.find(marker_start)
            && let Some(rel_end) = existing[start..].find(marker_end)
        {
            let end = start + rel_end + marker_end.len();
            let mut updated = String::new();
            updated.push_str(&existing[..start]);
            updated.push_str(block);
            updated.push_str(&existing[end..]);
            (updated, "updated".to_string())
        } else {
            let mut updated = existing.trim_end().to_string();
            if updated.is_empty() {
                updated = format!("#!/bin/sh\n\n{block}\n");
            } else {
                updated.push_str("\n\n");
                updated.push_str(block);
                updated.push('\n');
            }
            (updated, "appended".to_string())
        }
    } else {
        (
            format!("#!/bin/sh\nset -e\n\n{block}\n"),
            "created".to_string(),
        )
    };

    std::fs::write(hook_path, new_content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(hook_path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(hook_path, perms)?;
    }

    Ok((action, hook_path.to_path_buf()))
}

fn upsert_vault_gitattributes(root: &Path) -> Result<String> {
    let attr_path = root.join(".doctrack").join(".gitattributes");
    let rule = "*.md merge=doctrack";
    if attr_path.exists() {
        let existing = std::fs::read_to_string(&attr_path)?;
        if existing.lines().any(|l| l.trim() == rule) {
            return Ok("unchanged".to_string());
        }
        let mut updated = existing.trim_end().to_string();
        if !updated.is_empty() {
            updated.push('\n');
        }
        updated.push_str(rule);
        updated.push('\n');
        std::fs::write(&attr_path, updated)?;
        Ok("updated".to_string())
    } else {
        std::fs::write(&attr_path, format!("{rule}\n"))?;
        Ok("created".to_string())
    }
}

fn is_real_git_repo(root: &Path) -> bool {
    let rev_parse = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(root)
        .output()
        .is_ok_and(|o| o.status.success());
    if !rev_parse {
        return false;
    }
    std::process::Command::new("git")
        .args(["config", "--local", "--list"])
        .current_dir(root)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn configure_git_merge_driver(root: &Path) -> Result<()> {
    let set_name = std::process::Command::new("git")
        .args([
            "config",
            "--local",
            "merge.doctrack.name",
            "Doctrack semantic vault note merger",
        ])
        .current_dir(root)
        .status()
        .context("configuring merge.doctrack.name")?;
    if !set_name.success() {
        bail!("failed to configure `merge.doctrack.name` in git config");
    }

    let set_driver = std::process::Command::new("git")
        .args([
            "config",
            "--local",
            "merge.doctrack.driver",
            "doctrack merge-driver %O %A %B %P",
        ])
        .current_dir(root)
        .status()
        .context("configuring merge.doctrack.driver")?;
    if !set_driver.success() {
        bail!("failed to configure `merge.doctrack.driver` in git config");
    }

    Ok(())
}

fn resolve_git_dir(root: &Path) -> Option<PathBuf> {
    if let Ok(output) = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(root)
        .output()
        && output.status.success()
    {
        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !raw.is_empty() {
            let p = PathBuf::from(&raw);
            return Some(if p.is_absolute() { p } else { root.join(p) });
        }
    }
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        Some(dot_git)
    } else {
        None
    }
}

fn merge_json_hooks_file(
    path: &Path,
    entries: &[(&str, serde_json::Value)],
    top_level_default: Option<(&str, serde_json::Value)>,
) -> Result<String> {
    let existed = path.exists();
    let mut settings: serde_json::Value = if existed {
        let content = std::fs::read_to_string(path)?;
        if content.trim().is_empty() {
            serde_json::json!({})
        } else {
            serde_json::from_str(&content).map_err(|e| {
                anyhow::anyhow!(
                    "{} is not valid JSON ({e}) — fix or remove it before running setup-hooks",
                    path.display()
                )
            })?
        }
    } else {
        serde_json::json!({})
    };

    let Some(root_obj) = settings.as_object_mut() else {
        bail!("{} must contain a JSON object at top level", path.display());
    };

    if let Some((k, v)) = top_level_default {
        root_obj.entry(k).or_insert(v);
    }

    let hooks = root_obj
        .entry("hooks")
        .or_insert_with(|| serde_json::json!({}));
    if !hooks.is_object() {
        bail!(
            "{} has a non-object `hooks` entry — refusing to overwrite",
            path.display()
        );
    }

    let mut replaced_existing = false;
    for (event, new_hook) in entries {
        let hooks_obj = hooks.as_object_mut().expect("checked above");
        let entry = hooks_obj
            .entry(*event)
            .or_insert_with(|| serde_json::json!([]));
        let Some(arr) = entry.as_array_mut() else {
            bail!(
                "{} has a non-array `hooks.{event}` entry — refusing to overwrite",
                path.display()
            );
        };

        let had_doctrack = arr.iter().any(is_doctrack_hook);
        if had_doctrack {
            replaced_existing = true;
            arr.retain(|item| !is_doctrack_hook(item));
        }
        arr.push(new_hook.clone());
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let formatted = serde_json::to_string_pretty(&settings)?;
    std::fs::write(path, format!("{formatted}\n"))
        .with_context(|| format!("writing {}", path.display()))?;

    Ok(if !existed {
        "created".to_string()
    } else if replaced_existing {
        "updated".to_string()
    } else {
        "merged".to_string()
    })
}

fn is_doctrack_hook(value: &serde_json::Value) -> bool {
    let s = value.to_string();
    s.contains("doctrack") || s.contains("mcp__obsidian__")
}

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
