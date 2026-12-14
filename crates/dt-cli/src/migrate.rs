use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use walkdir::WalkDir;

use dt_index::Index;
use dt_index::validate::{IssueSeverity, validate_vault};

use crate::hooks::{has_legacy_claude_hooks, install_claude_hooks};

pub const MARKER_START: &str = "<!-- doctrack:start -->";
pub const MARKER_END: &str = "<!-- doctrack:end -->";
pub const TARGET_VERSION: &str = "4.1.0";

/// Scope for `doctrack migrate` (full migration or two-phase rollout).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrateScope {
    #[default]
    All,
    HarnessOnly,
    VaultOnly,
}

/// Options controlling `doctrack migrate`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MigrateOptions {
    pub dry_run: bool,
    pub no_claude_shim: bool,
    pub scope: MigrateScope,
}

/// Instruction-file collision scenario detected during migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstructionCase {
    NeitherExists,
    OnlyAgentsMd,
    OnlyClaudeMdDoctrackOnly,
    OnlyClaudeMdWithCustom,
    SymlinkPair,
    BothWithImport,
    TrueCollision,
}

/// Summary of `doctrack migrate`.
#[derive(Debug, Clone, Serialize)]
pub struct MigrateReport {
    pub dry_run: bool,
    pub scope: MigrateScope,
    pub needs_migration: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction_case: Option<InstructionCase>,
    pub actions: Vec<String>,
    pub warnings: Vec<String>,
    pub cleanup_hints: Vec<String>,
    pub validation_errors: usize,
    pub validation_warnings: usize,
}

/// Canonical managed Doctrack block written into `AGENTS.md`.
pub fn managed_agents_block() -> String {
    format!(
        "{MARKER_START}\n\
## Doctrack\n\n\
This project maintains a codebase knowledge graph in `.doctrack/` (Obsidian vault).\n\n\
### Before writing code\n\
1. Read `.doctrack/_project.md` for project layout and feature/component map.\n\
2. Run `doctrack docs <file>` or `doctrack search <query>` to load relevant feature/component notes.\n\
3. Check `.doctrack/concepts/` and `.doctrack/decisions/` for cross-cutting patterns and rejected alternatives.\n\n\
### After modifying code\n\
1. Run `doctrack impact <file>` to identify affected vault notes. A new file shows none: no note covers it yet.\n\
2. For each new module, write a component note under `.doctrack/components/<feature>/` that lists its files in `files:`, then add File Registry rows for those files. A registry row must name a note that exists.\n\
3. Update impacted feature/component notes, interfaces, or decision records and refresh `last_updated`.\n\
4. Write note prose by the writing rules in the doctrack skill (`references/writing.md`).\n\
5. Rename notes safely with `doctrack mv <old> <new>` and verify with `doctrack validate --all`.\n\n\
### CLI\n\
- `doctrack coverage` — vault stats and undocumented files\n\
- `doctrack refresh` — prioritized stale-doc plan\n\
- `doctrack validate --all` — check file refs, wikilinks, tags, and Mermaid\n\
{MARKER_END}"
    )
}

/// Migrate a repository from v2/v3 (`CLAUDE.md` + `.mcp.json` + `doctrack-mcp` + `doctrack/audience/claude`)
/// to v4 (`AGENTS.md` + `doctrack` CLI + `doctrack/audience/agent` + `.doctrack/.cache/`).
pub fn migrate(root: &Path, opts: MigrateOptions) -> Result<MigrateReport> {
    let mut actions = Vec::new();
    let mut warnings = Vec::new();
    let mut cleanup_hints = Vec::new();

    let instruction_case = if opts.scope != MigrateScope::VaultOnly {
        // 1. Clean legacy `.mcp.json` entries (only doctrack and bitbonsai/mcpvault)
        migrate_mcp_json(root, opts.dry_run, &mut actions)?;

        // 2. Upgrade legacy Claude Code hooks in `.claude/settings.json` if present
        if has_legacy_claude_hooks(root) {
            if opts.dry_run {
                actions.push(
                    "Would upgrade legacy `doctrack-mcp` / `mcp__obsidian__` hooks in `.claude/settings.json` to `doctrack` CLI hooks."
                        .to_string(),
                );
            } else {
                let installed = install_claude_hooks(root)?;
                actions.push(format!(
                    "Upgraded hooks in `{}` ({}).",
                    installed.path, installed.action
                ));
            }
        }

        // 3. Migrate `CLAUDE.md` / `AGENTS.md` using the 6-case state machine
        Some(migrate_instruction_files(
            root,
            opts,
            &mut actions,
            &mut warnings,
        )?)
    } else {
        None
    };

    // 4. Update `.doctrack/` vault (.gitignore, and optionally tags + doctrack_version)
    let rewrite_notes = opts.scope != MigrateScope::HarnessOnly;
    migrate_vault(root, opts.dry_run, rewrite_notes, &mut actions)?;

    // 5. Collect optional legacy cleanup hints (never delete external/global artifacts silently)
    collect_cleanup_hints(root, &mut cleanup_hints);

    // 6. Validate vault state
    let (validation_errors, validation_warnings) = count_vault_validation(root)?;
    let needs_migration = !actions.is_empty();

    Ok(MigrateReport {
        dry_run: opts.dry_run,
        scope: opts.scope,
        needs_migration,
        instruction_case,
        actions,
        warnings,
        cleanup_hints,
        validation_errors,
        validation_warnings,
    })
}

fn migrate_mcp_json(root: &Path, dry_run: bool, actions: &mut Vec<String>) -> Result<()> {
    let path = root.join(".mcp.json");
    if !path.exists() {
        return Ok(());
    }

    let raw = std::fs::read_to_string(&path)?;
    let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&raw) else {
        actions.push("Skipped `.mcp.json` (not valid JSON).".to_string());
        return Ok(());
    };

    let Some(root_obj) = doc.as_object_mut() else {
        return Ok(());
    };
    let Some(servers) = root_obj
        .get_mut("mcpServers")
        .and_then(|s| s.as_object_mut())
    else {
        return Ok(());
    };

    let mut removed = Vec::new();
    let remove_doctrack = servers
        .get("doctrack")
        .is_some_and(|v| v.to_string().contains("doctrack"));
    if remove_doctrack {
        servers.remove("doctrack");
        removed.push("doctrack");
    }

    let remove_obsidian = servers
        .get("obsidian")
        .is_some_and(|v| v.to_string().contains("mcpvault"));
    if remove_obsidian {
        servers.remove("obsidian");
        removed.push("obsidian");
    }

    if removed.is_empty() {
        return Ok(());
    }

    let now_empty = servers.is_empty() && root_obj.len() == 1;
    if dry_run {
        if now_empty {
            actions.push(format!(
                "Would remove [{}] from `.mcp.json` and delete now-empty `.mcp.json`.",
                removed.join(", ")
            ));
        } else {
            actions.push(format!(
                "Would remove [{}] from `.mcp.json` (preserving other MCP servers).",
                removed.join(", ")
            ));
        }
        return Ok(());
    }

    if now_empty {
        std::fs::remove_file(&path)?;
        actions.push(format!(
            "Removed [{}] and deleted empty `.mcp.json`.",
            removed.join(", ")
        ));
    } else {
        let formatted = serde_json::to_string_pretty(&doc)?;
        std::fs::write(&path, format!("{formatted}\n"))?;
        actions.push(format!(
            "Removed [{}] from `.mcp.json` (other MCP servers preserved).",
            removed.join(", ")
        ));
    }

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DoctrackPresence {
    Marked { start: usize, end: usize },
    LegacyHeading { start: usize, end: usize },
    AmbiguousMention,
    None,
}

fn inspect_doctrack_section(content: &str) -> DoctrackPresence {
    if let Some(start) = content.find(MARKER_START)
        && let Some(rel_end) = content[start..].find(MARKER_END)
    {
        let end = start + rel_end + MARKER_END.len();
        return DoctrackPresence::Marked { start, end };
    }

    // Scan lines tracking byte offsets outside fenced code blocks
    let mut in_fence = false;
    let mut offset = 0usize;
    let mut heading_start: Option<usize> = None;
    let mut heading_level = 0usize;

    for segment in content.split_inclusive('\n') {
        let line = segment.trim_end_matches(&['\r', '\n'][..]);
        let trimmed = line.trim();

        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            offset += segment.len();
            continue;
        }

        if !in_fence {
            if let Some(start) = heading_start {
                if let Some(lvl) = markdown_heading_level(trimmed)
                    && lvl <= heading_level
                {
                    return DoctrackPresence::LegacyHeading { start, end: offset };
                }
            } else if trimmed.eq_ignore_ascii_case("# Doctrack") {
                heading_start = Some(offset);
                heading_level = 1;
            } else if trimmed.eq_ignore_ascii_case("## Doctrack") {
                heading_start = Some(offset);
                heading_level = 2;
            }
        }

        offset += segment.len();
    }

    if let Some(start) = heading_start {
        return DoctrackPresence::LegacyHeading {
            start,
            end: content.len(),
        };
    }

    let lower = content.to_ascii_lowercase();
    if lower.contains("doctrack") {
        DoctrackPresence::AmbiguousMention
    } else {
        DoctrackPresence::None
    }
}

fn markdown_heading_level(trimmed: &str) -> Option<usize> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if hashes > 0 && hashes <= 6 && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        Some(hashes)
    } else {
        None
    }
}

fn upsert_agents_content(
    existing: Option<&str>,
    block: &str,
    warnings: &mut Vec<String>,
) -> String {
    let Some(content) = existing else {
        return format!("{block}\n");
    };

    match inspect_doctrack_section(content) {
        DoctrackPresence::Marked { start, end }
        | DoctrackPresence::LegacyHeading { start, end } => {
            let before = content[..start].trim_end();
            let after = content[end..].trim_start();
            let mut out = String::new();
            if !before.is_empty() {
                out.push_str(before);
                out.push_str("\n\n");
            }
            out.push_str(block);
            if !after.is_empty() {
                out.push_str("\n\n");
                out.push_str(after);
            }
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out
        }
        DoctrackPresence::AmbiguousMention => {
            warnings.push(
                "`AGENTS.md` mentions doctrack without `<!-- doctrack:start -->` markers or a `# Doctrack` heading; appended managed block without removing existing text."
                    .to_string(),
            );
            append_block(content, block)
        }
        DoctrackPresence::None => append_block(content, block),
    }
}

fn append_block(content: &str, block: &str) -> String {
    let trimmed = content.trim_end();
    if trimmed.is_empty() {
        format!("{block}\n")
    } else {
        format!("{trimmed}\n\n{block}\n")
    }
}

/// Remove only a cleanly bounded Doctrack section from `CLAUDE.md`.
/// Returns `(stripped_content, stripped_anything, ambiguous)`.
fn strip_clean_doctrack_block(content: &str) -> (String, bool, bool) {
    match inspect_doctrack_section(content) {
        DoctrackPresence::Marked { start, end }
        | DoctrackPresence::LegacyHeading { start, end } => {
            let before = content[..start].trim_end();
            let after = content[end..].trim_start();
            let combined = match (before.is_empty(), after.is_empty()) {
                (true, true) => String::new(),
                (false, true) => format!("{before}\n"),
                (true, false) => format!("{after}\n"),
                (false, false) => format!("{before}\n\n{after}\n"),
            };
            (combined, true, false)
        }
        DoctrackPresence::AmbiguousMention => (content.to_string(), false, true),
        DoctrackPresence::None => (content.to_string(), false, false),
    }
}

fn has_agents_import(content: &str) -> bool {
    let mut in_fence = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && (trimmed == "@AGENTS.md" || trimmed == "@./AGENTS.md") {
            return true;
        }
    }
    false
}

fn prepend_agents_import(content: &str) -> String {
    if has_agents_import(content) {
        return if content.ends_with('\n') || content.is_empty() {
            content.to_string()
        } else {
            format!("{content}\n")
        };
    }
    let trimmed = content.trim();
    if trimmed.is_empty() {
        "@AGENTS.md\n".to_string()
    } else {
        format!("@AGENTS.md\n\n{trimmed}\n")
    }
}

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn file_exists_or_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn migrate_instruction_files(
    root: &Path,
    opts: MigrateOptions,
    actions: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> Result<InstructionCase> {
    let agents_path = root.join("AGENTS.md");
    let claude_path = root.join("CLAUDE.md");
    let block = managed_agents_block();

    let agents_exists = file_exists_or_symlink(&agents_path);
    let claude_exists = file_exists_or_symlink(&claude_path);
    let agents_link = is_symlink(&agents_path);
    let claude_link = is_symlink(&claude_path);

    // Case 4: Symlink pair between AGENTS.md and CLAUDE.md
    if (claude_link || agents_link)
        && agents_exists
        && claude_exists
        && let (Ok(ca), Ok(cc)) = (agents_path.canonicalize(), claude_path.canonicalize())
        && ca == cc
    {
        let existing = std::fs::read_to_string(&ca)?;
        let updated = upsert_agents_content(Some(&existing), &block, warnings);
        write_if_changed(&ca, &existing, &updated, opts.dry_run, actions, root)?;
        warnings.push(
            "`AGENTS.md` and `CLAUDE.md` share a symlink; updated the target in place and preserved the symlink. \
             Consider replacing the symlink with a 1-line `@AGENTS.md` `CLAUDE.md` for Windows Git compatibility."
                .to_string(),
        );
        return Ok(InstructionCase::SymlinkPair);
    }

    // Case 1: Neither exists
    if !agents_exists && !claude_exists {
        let agents_content = format!("{block}\n");
        write_new_file(&agents_path, &agents_content, opts.dry_run, actions, root)?;
        if !opts.no_claude_shim {
            write_new_file(&claude_path, "@AGENTS.md\n", opts.dry_run, actions, root)?;
        }
        return Ok(InstructionCase::NeitherExists);
    }

    // Case 2: Only AGENTS.md exists
    if agents_exists && !claude_exists {
        let existing = std::fs::read_to_string(&agents_path)?;
        let updated = upsert_agents_content(Some(&existing), &block, warnings);
        write_if_changed(
            &agents_path,
            &existing,
            &updated,
            opts.dry_run,
            actions,
            root,
        )?;
        if !opts.no_claude_shim {
            write_new_file(&claude_path, "@AGENTS.md\n", opts.dry_run, actions, root)?;
        }
        return Ok(InstructionCase::OnlyAgentsMd);
    }

    // Case 3: Only CLAUDE.md exists
    if !agents_exists && claude_exists {
        let claude_raw = std::fs::read_to_string(&claude_path)?;
        let (stripped, _did_strip, ambiguous) = strip_clean_doctrack_block(&claude_raw);
        let agents_content = format!("{block}\n");
        write_new_file(&agents_path, &agents_content, opts.dry_run, actions, root)?;

        if ambiguous {
            warnings.push(
                "`CLAUDE.md` mentions doctrack without a clean heading boundary; kept all existing lines and prepended `@AGENTS.md` for manual review."
                    .to_string(),
            );
        }

        let case = if stripped.trim().is_empty() && !ambiguous {
            if !opts.no_claude_shim {
                write_if_changed(
                    &claude_path,
                    &claude_raw,
                    "@AGENTS.md\n",
                    opts.dry_run,
                    actions,
                    root,
                )?;
            }
            InstructionCase::OnlyClaudeMdDoctrackOnly
        } else {
            let new_claude = if opts.no_claude_shim {
                stripped
            } else {
                prepend_agents_import(&stripped)
            };
            write_if_changed(
                &claude_path,
                &claude_raw,
                &new_claude,
                opts.dry_run,
                actions,
                root,
            )?;
            InstructionCase::OnlyClaudeMdWithCustom
        };
        return Ok(case);
    }

    // Cases 5 & 6: Both AGENTS.md and CLAUDE.md exist as independent files
    let agents_raw = std::fs::read_to_string(&agents_path)?;
    let updated_agents = upsert_agents_content(Some(&agents_raw), &block, warnings);
    write_if_changed(
        &agents_path,
        &agents_raw,
        &updated_agents,
        opts.dry_run,
        actions,
        root,
    )?;

    let claude_raw = std::fs::read_to_string(&claude_path)?;
    let (stripped_claude, did_strip, ambiguous) = strip_clean_doctrack_block(&claude_raw);
    if ambiguous {
        warnings.push(
            "`CLAUDE.md` mentions doctrack without a clean heading boundary; preserved all existing lines for manual review."
                .to_string(),
        );
    }

    if has_agents_import(&claude_raw) {
        if did_strip {
            let normalized = if stripped_claude.trim().is_empty() {
                "@AGENTS.md\n".to_string()
            } else {
                prepend_agents_import(&stripped_claude)
            };
            write_if_changed(
                &claude_path,
                &claude_raw,
                &normalized,
                opts.dry_run,
                actions,
                root,
            )?;
        }
        return Ok(InstructionCase::BothWithImport);
    }

    // Case 6: True collision — both exist independently and CLAUDE.md lacks `@AGENTS.md`
    let new_claude = if opts.no_claude_shim {
        stripped_claude
    } else {
        prepend_agents_import(&stripped_claude)
    };
    write_if_changed(
        &claude_path,
        &claude_raw,
        &new_claude,
        opts.dry_run,
        actions,
        root,
    )?;
    warnings.push(
        "True collision detected: both `AGENTS.md` and `CLAUDE.md` had independent instructions. \
         Updated Doctrack instructions in `AGENTS.md`, preserved all custom rules in `CLAUDE.md`, and prepended `@AGENTS.md` so Claude Code loads both. \
         Review `AGENTS.md` and `CLAUDE.md` to consolidate any overlapping non-Doctrack rules."
            .to_string(),
    );

    Ok(InstructionCase::TrueCollision)
}

fn write_new_file(
    path: &Path,
    content: &str,
    dry_run: bool,
    actions: &mut Vec<String>,
    root: &Path,
) -> Result<()> {
    let rel = rel_display(root, path);
    if dry_run {
        actions.push(format!("Would create `{rel}`."));
    } else {
        std::fs::write(path, content).with_context(|| format!("creating {}", path.display()))?;
        actions.push(format!("Created `{rel}`."));
    }
    Ok(())
}

fn write_if_changed(
    path: &Path,
    old: &str,
    new: &str,
    dry_run: bool,
    actions: &mut Vec<String>,
    root: &Path,
) -> Result<()> {
    if old == new {
        return Ok(());
    }
    let rel = rel_display(root, path);
    if dry_run {
        actions.push(format!("Would update `{rel}`."));
    } else {
        std::fs::write(path, new).with_context(|| format!("updating {}", path.display()))?;
        actions.push(format!("Updated `{rel}`."));
    }
    Ok(())
}

fn migrate_vault(
    root: &Path,
    dry_run: bool,
    rewrite_notes: bool,
    actions: &mut Vec<String>,
) -> Result<()> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok(());
    }

    // 1. Add `.cache/` to `.doctrack/.gitignore`
    let gitignore_path = vault_root.join(".gitignore");
    let existing_gi = std::fs::read_to_string(&gitignore_path).unwrap_or_default();
    let has_cache_ignore = existing_gi
        .lines()
        .any(|l| matches!(l.trim(), ".cache" | ".cache/"));
    if !has_cache_ignore {
        if dry_run {
            actions.push("Would add `.cache/` to `.doctrack/.gitignore`.".to_string());
        } else {
            let mut next = existing_gi.trim_end().to_string();
            if !next.is_empty() {
                next.push('\n');
            }
            next.push_str(".cache/\n");
            std::fs::write(&gitignore_path, next)?;
            actions.push("Added `.cache/` to `.doctrack/.gitignore`.".to_string());
        }
    }

    if !rewrite_notes {
        return Ok(());
    }

    // 2. Rewrite `doctrack/audience/claude` -> `doctrack/audience/agent` and `doctrack_version` -> 4.0.0
    // ONLY inside YAML frontmatter (`--- ... ---`).
    let mut tags_migrated = 0usize;
    let mut versions_bumped = 0usize;

    for entry in WalkDir::new(&vault_root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.file_type().is_dir()
                && matches!(
                    name.as_ref(),
                    ".obsidian" | ".trash" | ".git" | ".smart-env" | ".cache"
                ))
        })
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let raw = std::fs::read_to_string(path)?;
        let (updated, changed_tag, changed_ver) = rewrite_note_frontmatter(&raw);
        if changed_tag {
            tags_migrated += 1;
        }
        if changed_ver {
            versions_bumped += 1;
        }
        if (changed_tag || changed_ver) && !dry_run {
            std::fs::write(path, updated)?;
        }
    }

    if tags_migrated > 0 {
        actions.push(format!(
            "{} `doctrack/audience/claude` → `doctrack/audience/agent` in {tags_migrated} note(s).",
            if dry_run { "Would migrate" } else { "Migrated" }
        ));
    }
    if versions_bumped > 0 {
        actions.push(format!(
            "{} `doctrack_version` to `{TARGET_VERSION}` in {versions_bumped} note(s).",
            if dry_run { "Would bump" } else { "Bumped" }
        ));
    }

    // 3. Schema 4.1: relationships as link properties, aliases, summaries, Bases views.
    let up = crate::properties::upgrade_vault(&vault_root, dry_run)?;
    let w = |would: &str, did: &str| {
        if dry_run {
            format!("Would {would}")
        } else {
            did.to_string()
        }
    };
    if up.features_linked + up.related_features_linked > 0 {
        actions.push(format!(
            "{} {} `feature` / `related_features` value(s) into links (`\"[[features/...]]\"`).",
            w("turn", "Turned"),
            up.features_linked + up.related_features_linked
        ));
    }
    if up.relationship_notes > 0 {
        actions.push(format!(
            "{} `## Relationships` bullets into `used_by` / `depends_on` / `implements` / `related` properties in {} note(s).",
            w("copy", "Copied"),
            up.relationship_notes
        ));
    }
    if up.aliases_added > 0 {
        actions.push(format!(
            "{} the note title as an `aliases` entry in {} note(s).",
            w("add", "Added"),
            up.aliases_added
        ));
    }
    if up.summaries_added > 0 {
        actions.push(format!(
            "{} a one-line `summary` property in {} note(s) (review these).",
            w("draft", "Drafted"),
            up.summaries_added
        ));
    }
    if up.summaries_redrafted > 0 {
        actions.push(format!(
            "{} {} summary property(ies) that an older drafter cut short, took from a decision's Context, or ended before its last list item.",
            w("redraft", "Redrafted"),
            up.summaries_redrafted
        ));
    }
    if up.relationship_sections_trimmed > 0 {
        actions.push(format!(
            "{} relationship links that only repeat the link properties from {} note(s) ({} inside bullets that keep other links); the properties now hold them.",
            w("remove", "Removed"),
            up.relationship_sections_trimmed,
            up.relationship_links_removed
        ));
    }
    if up.copies_replaced > 0 {
        actions.push(format!(
            "{} {} copied repo doc(s) in `references/` with notes that link to the original.",
            w("replace", "Replaced"),
            up.copies_replaced
        ));
    }
    if up.table_links_escaped > 0 {
        actions.push(format!(
            "{} the alias pipe in {} table link(s) across {} note(s) (`[[a|b]]` to `[[a\\|b]]`), so each link stays in its cell.",
            w("escape", "Escaped"),
            up.table_links_escaped,
            up.table_link_notes
        ));
    }
    if up.machine_retagged > 0 {
        actions.push(format!(
            "{} `doctrack/audience/machine` with `doctrack/audience/agent` and `generated: true` in {} note(s).",
            w("replace", "Replaced"),
            up.machine_retagged
        ));
    }
    if up.generated_hashes_written > 0 {
        actions.push(format!(
            "{} `generated_hash` for {} generated note(s), so validate can catch hand edits.",
            w("record", "Recorded"),
            up.generated_hashes_written
        ));
    }
    if up.views_written {
        actions.push(format!(
            "{} `.doctrack/{}` (Bases views).",
            w("write", "Wrote"),
            crate::properties::VIEWS_FILE
        ));
    }

    // 4. Key Symbols bullets name one symbol: add the path when the name
    //    has exactly one definition among the note's `files:`.
    let paired = crate::nav::pair_key_symbols(root, dry_run)?;
    if paired.bullets > 0 {
        actions.push(format!(
            "{} the path to {} Key Symbols bullet(s) in {} note(s) (`` `name` in `path` ``), so each names one symbol.",
            w("add", "Added"),
            paired.bullets,
            paired.notes
        ));
    }

    // 5. Browsing aids for people: the map canvas, folder overviews and
    //    shared Obsidian colors and bookmarks.
    let ob = crate::obsidian::obsidian(
        root,
        crate::obsidian::ObsidianOptions {
            dry_run,
            check: false,
        },
    )?;
    let touched = ob.written.len() + ob.removed.len();
    if touched > 0 {
        actions.push(format!(
            "{} the project map, {} and the shared Obsidian colors and bookmarks ({touched} file(s); `doctrack obsidian` keeps them current).",
            w("write", "Wrote"),
            if ob.overviews == 1 {
                "1 folder overview".to_string()
            } else {
                format!("{} folder overviews", ob.overviews)
            }
        ));
    }

    Ok(())
}

/// Rewrite `doctrack/audience/claude` and `doctrack_version` strictly inside the
/// leading YAML frontmatter fence (`--- ... ---`), leaving note prose untouched.
fn rewrite_note_frontmatter(content: &str) -> (String, bool, bool) {
    if !content.starts_with("---") {
        return (content.to_string(), false, false);
    }
    let Some(end_rel) = content[3..].find("\n---") else {
        return (content.to_string(), false, false);
    };
    let fm_start = 3;
    let fm_end = 3 + end_rel;
    let fm = &content[fm_start..fm_end];

    let mut changed_tag = false;
    let mut changed_ver = false;
    let mut new_lines = Vec::new();

    for line in fm.split('\n') {
        let trimmed = line.trim();
        if trimmed == "- doctrack/audience/claude" || trimmed == "doctrack/audience/claude" {
            new_lines.push(line.replace("doctrack/audience/claude", "doctrack/audience/agent"));
            changed_tag = true;
        } else if let Some(rest) = trimmed.strip_prefix("doctrack_version:") {
            let ver = rest.trim().trim_matches('"').trim_matches('\'');
            if ver != TARGET_VERSION {
                let indent: String = line.chars().take_while(|c| c.is_whitespace()).collect();
                new_lines.push(format!("{indent}doctrack_version: \"{TARGET_VERSION}\""));
                changed_ver = true;
            } else {
                new_lines.push(line.to_string());
            }
        } else {
            new_lines.push(line.to_string());
        }
    }

    if !changed_tag && !changed_ver {
        return (content.to_string(), false, false);
    }

    let mut out = String::with_capacity(content.len() + 16);
    out.push_str("---");
    out.push_str(&new_lines.join("\n"));
    out.push_str(&content[fm_end..]);
    (out, changed_tag, changed_ver)
}

/// Fast read-only scan returning human-readable migration notices for `doctrack coverage`.
/// Returns an empty list when the repository is already aligned with v4.
pub fn check_migration_notices(root: &Path) -> Vec<String> {
    let vault_root = dt_index::vault_location::vault_root(root);
    let mcp_legacy = has_legacy_mcp_servers(root);
    let hooks_legacy = has_legacy_claude_hooks(root);

    if !vault_root.exists() && !mcp_legacy && !hooks_legacy {
        return Vec::new();
    }

    let mut notices = Vec::new();
    if mcp_legacy {
        notices.push("legacy doctrack/mcpvault entries in `.mcp.json`".to_string());
    }
    if hooks_legacy {
        notices.push("legacy `doctrack-mcp` hooks in `.claude/settings.json`".to_string());
    }

    if vault_root.exists() {
        let agents_ok = std::fs::read_to_string(root.join("AGENTS.md"))
            .is_ok_and(|c| c.contains(MARKER_START) && c.contains(MARKER_END));
        if !agents_ok {
            notices.push("missing managed Doctrack section in `AGENTS.md`".to_string());
        }

        let gi_path = vault_root.join(".gitignore");
        if gi_path.exists()
            && let Ok(gi) = std::fs::read_to_string(&gi_path)
            && !gi.lines().any(|l| matches!(l.trim(), ".cache" | ".cache/"))
        {
            notices.push("missing `.cache/` in `.doctrack/.gitignore`".to_string());
        }

        let mut claude_tags = 0usize;
        let mut stale_versions = 0usize;
        for entry in WalkDir::new(&vault_root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir()
                    && matches!(
                        name.as_ref(),
                        ".obsidian" | ".trash" | ".git" | ".smart-env" | ".cache"
                    ))
            })
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "md") {
                continue;
            }
            if let Ok(raw) = std::fs::read_to_string(path) {
                let (_, changed_tag, changed_ver) = rewrite_note_frontmatter(&raw);
                if changed_tag {
                    claude_tags += 1;
                }
                if changed_ver {
                    stale_versions += 1;
                }
            }
        }
        if claude_tags > 0 {
            notices.push(format!(
                "{claude_tags} note(s) tagged `doctrack/audience/claude`"
            ));
        }
        if stale_versions > 0 {
            notices.push(format!(
                "{stale_versions} note(s) with `doctrack_version` != `{TARGET_VERSION}`"
            ));
        }
        if let Ok(up) = crate::properties::upgrade_vault(&vault_root, true) {
            if up.features_linked + up.related_features_linked + up.relationship_notes > 0 {
                notices.push(format!(
                    "{} note(s) keep relationships outside link properties (schema 4.1)",
                    up.notes_changed
                ));
            }
            if up.table_links_escaped > 0 {
                notices.push(format!(
                    "{} table link(s) in {} note(s) break across cells (unescaped `|`)",
                    up.table_links_escaped, up.table_link_notes
                ));
            }
            if up.machine_retagged > 0 {
                notices.push(format!(
                    "{} note(s) tagged `doctrack/audience/machine`",
                    up.machine_retagged
                ));
            }
        }
    }

    notices
}

fn has_legacy_mcp_servers(root: &Path) -> bool {
    let path = root.join(".mcp.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    let Some(servers) = doc.get("mcpServers").and_then(|s| s.as_object()) else {
        return false;
    };
    let has_dt = servers
        .get("doctrack")
        .is_some_and(|v| v.to_string().contains("doctrack"));
    let has_obs = servers
        .get("obsidian")
        .is_some_and(|v| v.to_string().contains("mcpvault"));
    has_dt || has_obs
}

/// UTC date the bundled writing rules (`references/writing.md`) shipped. Notes
/// whose `last_updated` is older were written before the rules existed.
pub const WRITING_RULES_SINCE: &str = "2026-12-13";

/// Count vault notes last updated before [`WRITING_RULES_SINCE`]. Notes without
/// a `last_updated` date are not counted.
pub fn count_notes_before_writing_rules(root: &Path) -> usize {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.is_dir() {
        return 0;
    }
    dt_index::vault::parse_vault(&vault_root)
        .map(|notes| {
            notes
                .iter()
                .filter_map(|n| n.frontmatter.last_updated.as_deref())
                .filter(|d| d.trim().get(..10).is_some_and(|d| d < WRITING_RULES_SINCE))
                .count()
        })
        .unwrap_or(0)
}

fn collect_cleanup_hints(root: &Path, hints: &mut Vec<String>) {
    // Prose is never rewritten here: rewriting needs an agent and a reviewable
    // diff, so migrate only points at the skill's optional style pass.
    let older_notes = count_notes_before_writing_rules(root);
    if older_notes > 0 {
        hints.push(format!(
            "{older_notes} note(s) predate doctrack's writing rules. They get the rules as agents edit them; for a one-time pass, ask your agent to run the \"Rewrite notes for style\" workflow in the doctrack skill and review the result as one change."
        ));
    }

    // Claude Code loads project skills only from `.claude/skills/`; every other
    // harness reads `.agents/skills/`. A `.claude/skills/doctrack` link to the
    // canonical copy is the v4 layout and must be kept.
    let canonical = root.join(".agents").join("skills").join("doctrack");
    let claude_skill = root.join(".claude").join("skills").join("doctrack");
    let canonical_exists = canonical.join("SKILL.md").is_file();
    let claude_meta = std::fs::symlink_metadata(&claude_skill).ok();
    let claude_ok = claude_meta.is_some()
        && matches!(
            (std::fs::canonicalize(&claude_skill), std::fs::canonicalize(&canonical)),
            (Ok(a), Ok(b)) if a == b
        );

    if !canonical_exists {
        if claude_meta.is_some() {
            hints.push(
                "Move the doctrack skill to the shared `.agents/skills/` location: `doctrack install-skill --force` writes `.agents/skills/doctrack` and replaces `.claude/skills/doctrack` with a link to it."
                    .to_string(),
            );
        }
    } else if !claude_ok {
        match claude_meta {
            None if root.join(".claude").is_dir() => hints.push(
                "Claude Code only loads project skills from `.claude/skills/`; run `doctrack install-skill` to link `.claude/skills/doctrack` to `.agents/skills/doctrack`."
                    .to_string(),
            ),
            None => {}
            Some(_) => hints.push(
                "`.claude/skills/doctrack` is a separate copy that Claude Code loads instead of `.agents/skills/doctrack`; run `doctrack install-skill --force` to replace it with a link."
                    .to_string(),
            ),
        }
    }

    for rel in [
        ".agents/skills/obsidian",
        ".claude/skills/obsidian",
        ".agents/skills/triage",
    ] {
        if root.join(rel).exists() {
            hints.push(format!(
                "Legacy external companion skill `{rel}` is no longer required by doctrack and can be removed if unused elsewhere: `rm -rf {rel}`"
            ));
        }
    }

    if let Ok(output) = std::process::Command::new("which")
        .arg("doctrack-mcp")
        .output()
        && output.status.success()
    {
        let bin = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !bin.is_empty() {
            hints.push(format!(
                "Legacy binary `doctrack-mcp` is still on PATH ({bin}); once all repos are migrated you can remove it (`cargo uninstall dt-mcp`)."
            ));
        }
    }
}

fn count_vault_validation(root: &Path) -> Result<(usize, usize)> {
    let vault_root = dt_index::vault_location::vault_root(root);
    if !vault_root.exists() {
        return Ok((0, 0));
    }
    let index = Index::new(root.to_path_buf(), vault_root);
    index.build_vault_only()?;
    let results = validate_vault(&index);
    let mut errors = 0usize;
    let mut warnings = 0usize;
    for res in results {
        for issue in res.issues {
            match issue.severity {
                IssueSeverity::Error => errors += 1,
                IssueSeverity::Warning => warnings += 1,
                IssueSeverity::Hint => {}
            }
        }
    }
    Ok((errors, warnings))
}

pub fn format_migrate(r: &MigrateReport) -> String {
    let mut out = String::new();
    if r.dry_run {
        out.push_str("## Doctrack Migration Preview (dry-run)\n\n");
    } else {
        out.push_str("## Doctrack Migration Complete\n\n");
    }

    if r.scope != MigrateScope::All {
        let label = match r.scope {
            MigrateScope::All => "all",
            MigrateScope::HarnessOnly => "harness-only",
            MigrateScope::VaultOnly => "vault-only",
        };
        out.push_str(&format!("Scope: `{label}`\n"));
    }

    if let Some(case) = r.instruction_case {
        out.push_str(&format!("Instruction file state: `{case:?}`\n"));
    }
    out.push('\n');

    if r.actions.is_empty() {
        out.push_str("No changes needed — repository is already up to date.\n");
    } else {
        out.push_str("### Actions\n");
        for a in &r.actions {
            out.push_str(&format!("- {a}\n"));
        }
    }

    if !r.warnings.is_empty() {
        out.push_str("\n### Review Needed\n");
        for w in &r.warnings {
            out.push_str(&format!("- {w}\n"));
        }
    }

    out.push_str(&format!(
        "\n### Vault Validation\n- {} error(s), {} warning(s)\n",
        r.validation_errors, r.validation_warnings
    ));

    if !r.cleanup_hints.is_empty() {
        out.push_str("\n### Optional Cleanup\n");
        for h in &r.cleanup_hints {
            out.push_str(&format!("- {h}\n"));
        }
    }

    out
}

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}
