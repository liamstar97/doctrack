use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

/// An embedded Agent Skill file compiled into the `doctrack` binary.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedSkillFile {
    pub rel_path: &'static str,
    pub content: &'static str,
}

/// All files belonging to the `doctrack` Agent Skill (`skills/doctrack/`).
pub const EMBEDDED_SKILL_FILES: &[EmbeddedSkillFile] = &[
    EmbeddedSkillFile {
        rel_path: "SKILL.md",
        content: include_str!("../../../skills/doctrack/SKILL.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/harness-integration.md",
        content: include_str!("../../../skills/doctrack/references/harness-integration.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/init-workflow.md",
        content: include_str!("../../../skills/doctrack/references/init-workflow.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/migrations.md",
        content: include_str!("../../../skills/doctrack/references/migrations.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/reconcile.md",
        content: include_str!("../../../skills/doctrack/references/reconcile.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/resolve.md",
        content: include_str!("../../../skills/doctrack/references/resolve.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/templates.md",
        content: include_str!("../../../skills/doctrack/references/templates.md"),
    },
    EmbeddedSkillFile {
        rel_path: "references/writing.md",
        content: include_str!("../../../skills/doctrack/references/writing.md"),
    },
];

/// Options controlling where and how `doctrack install-skill` writes files.
#[derive(Debug, Clone, Default)]
pub struct InstallSkillOptions {
    pub global: bool,
    pub dir_override: Option<PathBuf>,
    pub force: bool,
    /// Skip the `.claude/skills/doctrack` link (project and `--global` scopes only).
    pub no_claude_link: bool,
}

/// Summary of a `doctrack install-skill` invocation.
#[derive(Debug, Clone, Serialize)]
pub struct InstallSkillReport {
    pub target_dir: String,
    pub scope: String,
    pub version: String,
    pub files_written: Vec<String>,
    pub skipped_symlink: bool,
    /// What happened to `.claude/skills/doctrack` (absent for `--dir` installs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claude_link: Option<ClaudeLinkReport>,
}

/// Relative target of `.claude/skills/doctrack`, from inside `.claude/skills/`.
pub const CLAUDE_LINK_TARGET: &str = "../../.agents/skills/doctrack";

/// Outcome of making Claude Code see the canonical `.agents/skills/doctrack` copy.
///
/// Claude Code loads project skills only from `.claude/skills/`, while Codex,
/// Cursor, Gemini CLI, Copilot and Antigravity read `.agents/skills/`. The
/// installer keeps one canonical copy in `.agents/skills/doctrack` and points
/// `.claude/skills/doctrack` at it with a relative symlink.
#[derive(Debug, Clone, Serialize)]
pub struct ClaudeLinkReport {
    pub path: String,
    /// `created`, `already_linked`, `replaced`, `copied`, or `skipped`.
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn resolve_home_dir() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(profile));
    }
    bail!("could not determine home directory (`HOME` / `USERPROFILE` unset)")
}

/// Install the embedded `doctrack` Agent Skill into `.agents/skills/doctrack/`,
/// `~/.agents/skills/doctrack/` (`--global`), or a custom `--dir`.
pub fn install_skill(root: &Path, opts: InstallSkillOptions) -> Result<InstallSkillReport> {
    // `link_base` is the directory holding `.agents/` and `.claude/` (project root or home).
    let (target_dir, scope, link_base) = if let Some(dir) = opts.dir_override.clone() {
        (dir, "custom".to_string(), None)
    } else if opts.global {
        let home = resolve_home_dir()?;
        (
            home.join(".agents").join("skills").join("doctrack"),
            "global".to_string(),
            Some(home),
        )
    } else {
        (
            root.join(".agents").join("skills").join("doctrack"),
            "project".to_string(),
            Some(root.to_path_buf()),
        )
    };
    let link_base = link_base.filter(|_| !opts.no_claude_link);

    if let Ok(meta) = fs::symlink_metadata(&target_dir)
        && meta.file_type().is_symlink()
    {
        if !opts.force {
            // The canonical copy is managed elsewhere (e.g. a repo that links it to its
            // own source); Claude Code still needs its link to it.
            let claude_link = match &link_base {
                Some(base) => Some(ensure_claude_link(base, false)?),
                None => None,
            };
            return Ok(InstallSkillReport {
                target_dir: target_dir.display().to_string(),
                scope,
                version: env!("CARGO_PKG_VERSION").to_string(),
                files_written: Vec::new(),
                skipped_symlink: true,
                claude_link,
            });
        }
        fs::remove_file(&target_dir)
            .or_else(|_| fs::remove_dir(&target_dir))
            .with_context(|| format!("removing symlink at {}", target_dir.display()))?;
    }

    fs::create_dir_all(&target_dir)
        .with_context(|| format!("creating skill directory {}", target_dir.display()))?;

    let mut files_written = Vec::with_capacity(EMBEDDED_SKILL_FILES.len());
    for file in EMBEDDED_SKILL_FILES {
        let dest = target_dir.join(file.rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating directory {}", parent.display()))?;
        }
        fs::write(&dest, file.content)
            .with_context(|| format!("writing skill file {}", dest.display()))?;
        files_written.push(file.rel_path.to_string());
    }
    files_written.sort();

    let claude_link = match &link_base {
        Some(base) => Some(ensure_claude_link(base, opts.force)?),
        None => None,
    };

    Ok(InstallSkillReport {
        target_dir: target_dir.display().to_string(),
        scope,
        version: env!("CARGO_PKG_VERSION").to_string(),
        files_written,
        skipped_symlink: false,
        claude_link,
    })
}

/// Point `<base>/.claude/skills/doctrack` at `<base>/.agents/skills/doctrack`.
///
/// - Missing: create the relative symlink [`CLAUDE_LINK_TARGET`].
/// - Already a link that resolves to the canonical copy: leave it.
/// - Any other link, or a real directory (a v3 copy): leave it unless `force`,
///   which replaces it with the link.
/// - The canonical copy is missing: skip.
///
/// Where symlinks can't be created (Windows without Developer Mode), the skill
/// files are copied instead and the report says so.
pub fn ensure_claude_link(base: &Path, force: bool) -> Result<ClaudeLinkReport> {
    let canonical = base.join(".agents").join("skills").join("doctrack");
    let link = base.join(".claude").join("skills").join("doctrack");
    let path = link.display().to_string();
    let report = |action: &str, note: Option<String>| ClaudeLinkReport {
        path: path.clone(),
        action: action.to_string(),
        note,
    };

    if !canonical.join("SKILL.md").is_file() {
        return Ok(report(
            "skipped",
            Some(format!(
                "no skill at {}; run `doctrack install-skill` first",
                canonical.display()
            )),
        ));
    }

    let mut replaced = false;
    if let Ok(meta) = fs::symlink_metadata(&link) {
        let is_link = meta.file_type().is_symlink();
        // Also covers `.claude/skills` itself being a link to `.agents/skills`: then
        // `link` *is* the canonical directory and must never be removed.
        if links_to_canonical(&link, &canonical) {
            return Ok(report("already_linked", None));
        }
        if !force {
            let what = if is_link {
                "a symlink to another location"
            } else if meta.is_dir() {
                "a separate copy (likely left from doctrack v3), which Claude Code loads instead of the canonical skill"
            } else {
                "a file"
            };
            return Ok(report(
                "skipped",
                Some(format!(
                    "{} is {what}; pass `--force` to replace it with a link to {CLAUDE_LINK_TARGET}",
                    link.display()
                )),
            ));
        }
        if is_link || meta.is_file() {
            fs::remove_file(&link)
                .or_else(|_| fs::remove_dir(&link))
                .with_context(|| format!("removing {}", link.display()))?;
        } else {
            fs::remove_dir_all(&link).with_context(|| format!("removing {}", link.display()))?;
        }
        replaced = true;
    }

    let parent = link.parent().expect("link path has a parent");
    fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;

    match make_dir_symlink(Path::new(CLAUDE_LINK_TARGET), &link) {
        Ok(()) => Ok(report(if replaced { "replaced" } else { "created" }, None)),
        Err(err) => {
            copy_dir(&canonical, &link).with_context(|| {
                format!(
                    "could not link ({err}) or copy the skill into {}",
                    link.display()
                )
            })?;
            Ok(report(
                "copied",
                Some(format!(
                    "symlinks are unavailable here ({err}); copied the skill instead. Re-run `doctrack install-skill --force` after updating to refresh it"
                )),
            ))
        }
    }
}

fn links_to_canonical(link: &Path, canonical: &Path) -> bool {
    match (fs::canonicalize(link), fs::canonicalize(canonical)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(unix)]
fn make_dir_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn make_dir_symlink(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

#[cfg(not(any(unix, windows)))]
fn make_dir_symlink(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "symlinks unsupported on this platform",
    ))
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// Format an [`InstallSkillReport`] for terminal output.
pub fn format_install_skill(r: &InstallSkillReport) -> String {
    if r.skipped_symlink {
        let mut out = format!(
            "Skipped symlinked skill directory at {} ({} scope).\nPass `--force` to replace the symlink with embedded v{} skill files.\n",
            r.target_dir, r.scope, r.version
        );
        if let Some(link) = &r.claude_link {
            out.push_str(&format_claude_link(link));
        }
        return out;
    }

    let mut out = format!(
        "Installed doctrack Agent Skill v{} ({} scope) into {} ({} files):\n",
        r.version,
        r.scope,
        r.target_dir,
        r.files_written.len()
    );
    for file in &r.files_written {
        out.push_str(&format!("  - {file}\n"));
    }
    if let Some(link) = &r.claude_link {
        out.push_str(&format_claude_link(link));
    }
    out
}

/// One-line summary of the Claude Code link step.
pub fn format_claude_link(l: &ClaudeLinkReport) -> String {
    let head = match l.action.as_str() {
        "created" => format!("Linked {} -> {CLAUDE_LINK_TARGET} for Claude Code", l.path),
        "replaced" => format!(
            "Replaced {} with a link to {CLAUDE_LINK_TARGET} for Claude Code",
            l.path
        ),
        "already_linked" => format!("Claude Code link already in place at {}", l.path),
        "copied" => format!("Copied the skill into {} for Claude Code", l.path),
        _ => format!("Did not link {} for Claude Code", l.path),
    };
    match &l.note {
        Some(note) => format!("{head}: {note}\n"),
        None => format!("{head}\n"),
    }
}
