---
feature: dt-mcp
type: component
files:
  - crates/dt-mcp/build.rs
  - crates/dt-mcp/src/main.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# CLI and Hooks

## Responsibility

Provides the `doctrack-mcp` binary entrypoint, dispatches one-shot CLI subcommands (`--coverage`, `--check-impact`, `--validate-note`, `--setup-hooks`, `--update`, `--version`, `--help`), fails fast on unrecognized flags, and merges Claude Code hooks into `.claude/settings.json`.

## Internal Logic

`main` inspects `std::env::args().skip(1)` before initializing tracing or stdio MCP transport. Unknown flags or missing flag values (validated via `require_arg`) print help and exit with code 2 instead of hanging on stdio. `project_root` reads `DOCTRACK_ROOT` or falls back to the working directory. `setup_hooks` safely parses existing `.claude/settings.json` (refusing to clobber malformed JSON) and appends `SessionStart` (`--coverage`) and `PostToolUse` (`--validate-note` on `mcp__obsidian__write_note|patch_note` stdin JSON) hooks using PATH-relative `doctrack-mcp`.

```mermaid
flowchart TD
    Entry[main] --> Flag{CLI flag?}
    Flag -->|--coverage| Cov[run_coverage]
    Flag -->|--check-impact| Impact[run_check_impact]
    Flag -->|--validate-note| Val[run_validate_note]
    Flag -->|--setup-hooks| Hooks[setup_hooks]
    Flag -->|--update| Upd[run_update]
    Flag -->|none| MCP[DoctrackMcp stdio]
    Flag -->|unknown| Exit2[Exit 2]
```

## Key Symbols

- Entry & helpers: `main`, `require_arg`, `project_root`, `print_version`, `print_help`.
- One-shot commands: `run_check_impact`, `run_validate_note`, `run_coverage`, `run_update`, `setup_hooks`.
- Build script: `crates/dt-mcp/build.rs` sets compile-time `GIT_HASH`.

## Relationships

- **Parent feature**: [[features/dt-mcp|dt-mcp]]
- **Starts**: [[components/dt-mcp/mcp-tools|MCP Tools]]
- **Uses**: [[components/dt-index/index-store|Index Store]], [[components/dt-index/vault-parser|Vault Parser]]
- **Guides**: [[guides/development|Development Guide]]
