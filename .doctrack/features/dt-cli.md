---
feature: dt-cli
type: feature
doctrack_version: "4.1.0"
files:
  - crates/dt-cli/build.rs
  - crates/dt-cli/src/lib.rs
  - crates/dt-cli/src/main.rs
  - crates/dt-cli/src/commands.rs
  - crates/dt-cli/src/install_skill.rs
  - crates/dt-cli/src/mv.rs
  - crates/dt-cli/src/obsidian.rs
  - crates/dt-cli/src/hooks.rs
  - crates/dt-cli/src/merge_driver.rs
  - crates/dt-cli/src/migrate.rs
  - crates/dt-cli/src/properties.rs
  - crates/dt-cli/src/update_check.rs
  - crates/dt-cli/tests/cli_integration.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "dt-cli builds the standalone doctrack binary, which replaces the dt-mcp server with a daemon-free command line for code and doc queries, safe note moves, hook setup for many harnesses and migration to v4."
---
# dt-cli

## Purpose

`dt-cli` (package `doctrack`) compiles the standalone `doctrack` CLI binary, replacing the legacy `dt-mcp` server with a fast, zero-daemon, harness-agnostic command-line interface supporting `--json` output, full code↔doc queries, safe note moves (`mv`), multi-harness hook installation (`setup-hooks`), and v2/v3 → v4 migration (`migrate`).

## Architecture

```mermaid
flowchart TD
    Main[CLI Entrypoint] --> Cmds[CLI Commands]
    Main --> Mover[Note Mover]
    Main --> Hooks[Hooks and Migrate]
    Cmds --> Index[dt-index]
    Mover --> Index
    Hooks --> Index
    class Main,Cmds,Mover,Hooks,Index internal-link;
```

## Components

- [[components/dt-cli/cli-entrypoint|CLI Entrypoint]] — Argument parsing (`--json`, `--root`, legacy flag aliases), `version_string`, `emit`, `print_help`, and `GIT_HASH` build script.
- [[components/dt-cli/commands|CLI Commands]] — `coverage`, `validate`, `impact`, `docs_for_file`, `resolve_symbol`, `stale`, `refresh`, `search`, `backlinks`, and `run_update` (prebuilt GitHub Releases + cargo fallback).
- [[components/dt-cli/install-skill|Skill Installer and Release Distribution]] — `install_skill` (`EmbeddedSkillFile`, `EMBEDDED_SKILL_FILES`, `InstallSkillOptions`, `InstallSkillReport`, `resolve_home_dir`, `format_install_skill`) embedding `skills/doctrack/` plus `scripts/install.mjs`, `install.sh`, `install.ps1`, and `.github/workflows/release.yml`.
- [[components/dt-cli/update-check|Release Update Checker and Skill Drift Detection]] — Cached 24h GitHub Release checks (`check_for_update_cached`, `check_for_update_now`), `SKILL.md` drift detection (`check_skill_version_drift`), and guided upgrade flow.
- [[components/dt-cli/note-mover|Note Mover]] — `move_note` and `rewrite_wikilinks_in_markdown` preserving `#anchor` and `|alias` suffixes while skipping code spans.
- [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]] — Multi-harness `setup_hooks` (`auto`, `claude`, `gemini`, `cursor`, `codex`, `copilot`, `git` + `pre-merge-commit`), collision-safe `migrate` (`--check`, `--harness-only`, `--vault-only`), and `check_migration_notices`.
- [[components/dt-cli/merge-driver|Semantic Vault Merge Driver]] — `doctrack merge-driver` merging `.doctrack/` notes by field, section and row, with conflict blocks and ledger entries in place of git markers.
- [[components/dt-cli/vault-modes|Vault Modes]] — `doctrack init --mode`, `doctrack mode` and `doctrack vault path`: shared or personal vaults and a checked move between them.
- [[components/dt-cli/reconcile|Reconcile]] — `doctrack reconcile plan`, `apply --mechanical` and `signal`: the opt-in quality pass for older vaults and the line `refresh` prints when one is worth it.
- [[components/dt-cli/reconcile-pass|Reconcile Pass]] — `doctrack reconcile next`, `done`, `score`, `report` and `facts`: hands an agent one batch at a time and checks it lost no fact before the batch counts.
- [[components/dt-cli/nav-command|Nav Command]] — `doctrack nav` and the migrate step that adds paths to bare Key Symbols names.
- [[components/dt-cli/resolve-conflicts|Resolve Conflicts]] — `doctrack resolve --list/--apply/--defer/--flag/--auto` working the merge conflict queue, with the 14-day and 3-attempt escalation.
- [[components/dt-cli/obsidian-browsing|Obsidian Browsing]] — `doctrack obsidian`: the project map canvas, folder overview notes, colors by note type and a Doctrack bookmarks group.

## Key Files

- `crates/dt-cli/build.rs` — Embeds `GIT_HASH` at compile time.
- `crates/dt-cli/src/lib.rs` — Re-exports `commands`, `hooks`, `migrate`, `mv`.
- `crates/dt-cli/src/main.rs` — Binary entrypoint and subcommand dispatch.
- `crates/dt-cli/src/commands.rs` — Core query, refresh, and release-update handlers + text formatters.
- `crates/dt-cli/src/install_skill.rs` — Embedded Agent Skill extraction and symlink-safe installation.
- `crates/dt-cli/src/mv.rs` — Vault note move and backlink rewrite logic.
- `crates/dt-cli/src/obsidian.rs` — Project map canvas, folder overviews and shared Obsidian colors and bookmarks.
- `crates/dt-cli/src/update_check.rs` — Release update check cache and skill version drift detector.
- `crates/dt-cli/src/hooks.rs` — Multi-harness hooks (each gated on `doctrack` being on `PATH`), optional `.doctrack/hooks/session-start.sh` installer, `pre-commit`, `pre-merge-commit`, and `.doctrack/.gitattributes` + Git merge driver setup.
- `crates/dt-cli/src/merge_driver.rs` — Vault note merge driver: field rules, section and row merges, conflict blocks, ledger entries and a coverage check.
- `crates/dt-cli/src/migrate.rs` — v2/v3 → v4 repository migrator.
- `crates/dt-cli/tests/cli_integration.rs` — End-to-end binary integration tests.

## Dependencies

- **Internal**: [[features/dt-index|dt-index]].
- **Concepts**: [[concepts/two-half-architecture|Two-Half Architecture]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]].
- **Decisions**: [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]], [[decisions/adopted-agents-md-and-agent-skills-standard|Adopted AGENTS.md and Agent Skills Standard]], [[decisions/guarded-hooks-and-opt-in-session-installer|Guarded Hooks and Opt-In Session Installer]].
- **Interfaces**: [[interfaces/cli-surface|CLI Surface]], [[interfaces/dt-index-api|dt-index API]].
- **Guides**: [[guides/development|Development Guide]].
- **External**: `serde`, `serde_json`, `chrono`, `nucleo-matcher`, `walkdir`, `anyhow`, `tracing`.

## API Surface

Subcommands: `init [--mode shared|personal]`, `mode [shared|personal] [--keep-shared]`, `vault path`, `coverage`, `validate [<note> | --all] [--strict]`, `impact <file>`, `docs <file>`, `resolve <symbol>`, `resolve --list [--json] | --apply ID | --defer ID | --flag ID | --auto`, `stale`, `refresh`, `search <query>`, `mv <old> <new> [--dry-run]`, `backlinks <note>`, `setup-hooks [target] [--install-script]`, `migrate [--check|--dry-run] [--harness-only|--vault-only] [--no-claude-shim]`, `merge-driver <base> <ours> <theirs> [path]`, `cache [status | clear]`, `install-skill [-g|--global] [--dir <dir>] [--force]`, `update [--check] [--no-lsp] [--from-source] [--version <tag>] [--bin-dir <dir>]`.

## Notes

`validate`, `stale`, `backlinks`, and `mv` use `Index::build_vault_only()` to avoid tree-sitter parsing overhead, while full-index commands reuse `.doctrack/.cache/` (`symbols-v1.json`). Core entrypoint helpers (`default_project_root`, `require_single_arg`, `reject_extra_args`, `fail_usage`) and move helpers (`UpdatedBacklinkFile`, `MoveReport`, `format_move`, `replace_wikilink_target`) are kept modular in `dt-cli`.
