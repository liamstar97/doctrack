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
        rel_path: "references/templates.md",
        content: include_str!("../../../skills/doctrack/references/templates.md"),
    },
];

/// Options controlling where and how `doctrack install-skill` writes files.
#[derive(Debug, Clone, Default)]
pub struct InstallSkillOptions {
    pub global: bool,
    pub dir_override: Option<PathBuf>,
    pub force: bool,
}

/// Summary of a `doctrack install-skill` invocation.
#[derive(Debug, Clone, Serialize)]
pub struct InstallSkillReport {
    pub target_dir: String,
    pub scope: String,
    pub version: String,
    pub files_written: Vec<String>,
    pub skipped_symlink: bool,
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
    let (target_dir, scope) = if let Some(dir) = opts.dir_override {
        (dir, "custom".to_string())
    } else if opts.global {
        let home = resolve_home_dir()?;
        (
            home.join(".agents").join("skills").join("doctrack"),
            "global".to_string(),
        )
    } else {
        (
            root.join(".agents").join("skills").join("doctrack"),
            "project".to_string(),
        )
    };

    if let Ok(meta) = fs::symlink_metadata(&target_dir)
        && meta.file_type().is_symlink()
    {
        if !opts.force {
            return Ok(InstallSkillReport {
                target_dir: target_dir.display().to_string(),
                scope,
                version: env!("CARGO_PKG_VERSION").to_string(),
                files_written: Vec::new(),
                skipped_symlink: true,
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

    Ok(InstallSkillReport {
        target_dir: target_dir.display().to_string(),
        scope,
        version: env!("CARGO_PKG_VERSION").to_string(),
        files_written,
        skipped_symlink: false,
    })
}

/// Format an [`InstallSkillReport`] for terminal output.
pub fn format_install_skill(r: &InstallSkillReport) -> String {
    if r.skipped_symlink {
        return format!(
            "Skipped symlinked skill directory at {} ({} scope).\nPass `--force` to replace the symlink with embedded v{} skill files.",
            r.target_dir, r.scope, r.version
        );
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
    out
}
