---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/hooks.rs
  - crates/dt-cli/src/migrate.rs
  - crates/dt-cli/src/properties.rs
  - crates/dt-cli/tests/cli_integration.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
depends_on:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-index/vault-validator|Vault Validator]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]]"
  - "[[decisions/adopted-agents-md-and-agent-skills-standard|Adopted AGENTS.md and Agent Skills Standard]]"
  - "[[decisions/guarded-hooks-and-opt-in-session-installer|Guarded Hooks and Opt-In Session Installer]]"
aliases:
  - "Hooks and Migrate"
summary: "Implements multi-harness lifecycle hook installation (setup_hooks for claude, gemini, cursor, codex, copilot, git, and auto) and deterministic v2/v3 → v4 repository migration (migrate with a 6-case AGENTS.md/CLAUDE.md collision state machine), verified by crates/dt-cli/tests/cli_integration.rs."
---
# Hooks and Migrate

## Responsibility

Implements multi-harness lifecycle hook installation (`setup_hooks` for `claude`, `gemini`, `cursor`, `codex`, `copilot`, `git`, and `auto`) and deterministic v2/v3 → v4 repository migration (`migrate` with a 6-case `AGENTS.md`/`CLAUDE.md` collision state machine), verified by `crates/dt-cli/tests/cli_integration.rs`.

## Internal Logic

`setup_hooks` merges `doctrack coverage` and stdin-JSON `.doctrack/*.md` validation hooks into each harness's native config (`merge_json_hooks_file`, replacing any legacy `doctrack-mcp`/`mcp__obsidian__` entries identified by `is_doctrack_hook`), or installs marker-guarded `pre-commit` + `pre-merge-commit` shell hooks, `.doctrack/.gitattributes`, and `merge.doctrack.driver` configuration in real Git repos (`install_git_hooks`). The `pre-commit` block first runs `GIT_LEDGER_STAGE`, which stages `.doctrack/.conflicts/` so ledger entries the merge driver wrote land in the next commit. Both git hooks then run `GIT_MARKER_CHECK`, a shell and awk check that reads each staged `.doctrack/*.md` blob and refuses the commit when one holds git conflict markers. It needs no doctrack binary, so it also runs where doctrack isn't installed. The git hooks set `DOCTRACK_VAULT` to the repo's `.doctrack/` when they run `validate --all` or `migrate --check`, so they never check a personal copy. `remove_git_hooks` strips both marker blocks and the `merge.doctrack` config when [[components/dt-cli/vault-modes|Vault Modes]] makes a vault personal, and `install_shared_git_hooks` puts them back. `SESSION_COVERAGE_CMD` and the session script run coverage when `.doctrack/` exists or `doctrack vault path` succeeds. Every other generated command is gated on `DOCTRACK_AVAILABLE_TEST` (`command -v doctrack`) and exits 0 silently when the binary is missing; a failing `validate --all` in a git hook stops the commit; `GIT_MERGE_DRIVER_CMD` falls back to `git merge-file`. `SetupHooksOptions::install_script` makes `write_session_start_script` write `SESSION_START_SCRIPT` (`.doctrack/hooks/session-start.sh`, body from `session_start_script_body`, which fills `SESSION_START_SCRIPT_TEMPLATE` with the generating `v{CARGO_PKG_VERSION}` tag as the default `DOCTRACK_VERSION`), which installs that doctrack release via `install.sh` when missing and then runs coverage; `session_script_enabled` / `session_command` point every `SessionStart` hook at it (`SESSION_INSTALL_CMD`, Claude timeout 300 s) for as long as the file exists, so `migrate`'s `install_claude_hooks` call preserves it. When the Claude target is installed, `setup_hooks` also calls `ensure_claude_link` (no force) so `.claude/skills/doctrack` points at `.agents/skills/doctrack`, adding a `claude-skill-link` entry or a note when no skill is installed yet. `migrate` supports `MigrateScope` (`All`, `HarnessOnly`, `VaultOnly`) and `--check` (plus read-only `check_migration_notices`): it cleans `doctrack`/`mcpvault` entries from `.mcp.json`, upgrades legacy hooks, reconciles `AGENTS.md`/`CLAUDE.md` across all 6 collision cases without deleting custom content on ambiguous mentions, adds `.cache/` to `.doctrack/.gitignore`, and rewrites YAML frontmatter tags/versions. `migrate_vault` then calls `upgrade_vault` in `properties.rs` for schema 4.1. That step turns `feature` and `related_features` slugs into quoted links, copies `## Relationships` bullets into `used_by`, `depends_on`, `implements` and `related` (`relationship_key`, `relationship_links`), adds the H1 title to `aliases` when it differs from the file stem and is unique (`NameIndex`) and the note isn't `generated: true`, drafts a `summary` from the first prose paragraph (`draft_summary`, skipping `SKIPPED_SECTIONS`), and writes `VIEWS_BASE` to `_views.base`. Next, `pair_key_symbols` from [[components/dt-cli/nav-command|Nav Command]] adds the path to bare Key Symbols bullets whose name one of the note's files defines, and `count_vault_validation` leaves hints out of its counts. It edits only frontmatter, never overwrites an existing property, and a second run changes nothing. `collect_cleanup_hints` treats a `.claude/skills/doctrack` link to the canonical copy as the v4 layout (no hint), suggests `doctrack install-skill` when Claude Code is in use but the link is missing, and `doctrack install-skill --force` when `.claude/skills/doctrack` is a separate copy; it never deletes it. It also counts notes whose `last_updated` is older than `WRITING_RULES_SINCE` (`count_notes_before_writing_rules`) and, when any exist, suggests the skill's optional "Rewrite notes for style" pass; migrate never rewrites note prose itself.

```mermaid
flowchart TD
    Mig[migrate] --> MCP[migrate_mcp_json]
    Mig --> Hooks[install_claude_hooks]
    Mig --> Inst[migrate_instruction_files]
    Inst --> Cases[6 InstructionCase handlers]
    Mig --> Vault[migrate_vault]
    Vault --> Val[count_vault_validation]
```

## Key Symbols

- Hooks (`hooks.rs`): `HookTarget` (`parse`, `as_str`), `InstalledHook`, `SetupHooksReport`, `SetupHooksOptions`, `setup_hooks`, `write_session_start_script`, `session_script_enabled`, `session_command`, `format_setup_hooks`, `has_legacy_claude_hooks`, `install_claude_hooks`, `install_gemini_hooks`, `install_cursor_hooks`, `install_codex_hooks`, `install_copilot_hooks`, `install_git_hooks`, `install_shared_git_hooks`, `remove_git_hooks`, `upsert_shell_hook`, `upsert_vault_gitattributes`, `is_real_git_repo`, `configure_git_merge_driver`, `detect_targets`, `resolve_git_dir`, `merge_json_hooks_file`, `is_doctrack_hook`, `DOCTRACK_AVAILABLE_TEST`, `SESSION_START_SCRIPT`, `SESSION_START_SCRIPT_BODY`, `SESSION_COVERAGE_CMD`, `SESSION_INSTALL_CMD`, `GIT_MERGE_DRIVER_CMD`, `GIT_LEDGER_STAGE`, `GIT_MARKER_CHECK`, `STDIN_VALIDATE_CMD`, `GIT_MARKER_START`, `GIT_MARKER_END`, `GIT_PRE_MERGE_START`, `GIT_PRE_MERGE_END`.
- Migrate (`migrate.rs`): `MigrateScope`, `MigrateOptions`, `InstructionCase`, `MigrateReport`, `DoctrackPresence`, `migrate`, `check_migration_notices`, `has_legacy_mcp_servers`, `managed_agents_block`, `migrate_mcp_json`, `inspect_doctrack_section`, `markdown_heading_level`, `upsert_agents_content`, `append_block`, `strip_clean_doctrack_block`, `has_agents_import`, `prepend_agents_import`, `is_symlink`, `file_exists_or_symlink`, `migrate_instruction_files`, `write_new_file`, `write_if_changed`, `migrate_vault`, `rewrite_note_frontmatter`, `collect_cleanup_hints`, `count_notes_before_writing_rules`, `WRITING_RULES_SINCE`, `count_vault_validation`, `format_migrate`, `rel_display` in `crates/dt-cli/src/migrate.rs`, `MARKER_START`, `MARKER_END`, `TARGET_VERSION`.
- Properties (`properties.rs`): `upgrade_vault`, `upgrade_note`, `NoteUpgrade`, `VaultUpgrade`, `NameIndex`, `relationship_key`, `relationship_links`, `raw_wikilinks`, `draft_summary`, `strip_markup`, `strip_md_links`, `first_sentence`, `cap_words`, `collect_notes`, `yq`, `RELATIONSHIP_KEYS`, `SUMMARY_TYPES`, `SKIPPED_SECTIONS`, `VIEWS_FILE`, `VIEWS_BASE`.
- Integration suite (`crates/dt-cli/tests/cli_integration.rs`): `Fixture`, `TempDir`, `cli_query_commands_and_json_parity`, `validate_exit_codes_and_schema_checks`, `mv_and_backlinks_rewrite_preserving_anchors_and_aliases`, `setup_hooks_supports_all_harnesses_and_git_idempotently`, `migrate_handles_all_instruction_collision_cases_and_vault_upgrades`, `migrate_check_and_two_phase_flags_and_coverage_notice`, `real_git_merge_with_doctrack_merge_driver`, `cache_status_and_clear_lifecycle`, `update_check_notice_in_coverage_and_skill_drift_and_update_check_cmd`, `generated_hooks_skip_cleanly_when_doctrack_is_missing`, `setup_hooks_install_script_writes_and_wires_session_installer`, `setup_hooks_claude_links_installed_skill`, `migrate_keeps_claude_skill_link_and_flags_gaps`, `migrate_suggests_style_pass_without_rewriting_prose`, `install_skill_no_claude_link_flag`, `install_skill_links_when_canonical_is_a_managed_symlink`, `property_links_count_for_backlinks_validate_and_mv`, `json_out`, `assert_claude_link`, `path_without_doctrack`, `path_with_doctrack`, `run_hook_cmd`, `hook_commands`, `missing_has`, `HARNESS_HOOK_FILES`.

