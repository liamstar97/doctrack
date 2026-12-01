---
feature: dt-mcp
type: feature
doctrack_version: "3.0.0"
files:
  - crates/dt-mcp/build.rs
  - crates/dt-mcp/src/main.rs
  - crates/dt-mcp/src/tools.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/claude
---
# dt-mcp

## Purpose

`dt-mcp` compiles the `doctrack-mcp` binary, serving the `dt-index` knowledge graph to Claude Code and other MCP clients over stdio (8 tools) while also offering fast one-shot CLI commands for Claude Code hooks and terminal checks.

## Architecture

```mermaid
flowchart TD
    Main[CLI and Hooks] -->|no flags| Server[MCP Tools]
    Main -->|--coverage / --validate-note / --check-impact| Index[dt-index]
    Main -->|--setup-hooks| Settings[.claude/settings.json]
    Server -->|tools| Index
    Server -->|spawns| Watcher[dt-watch]
    class Main,Server,Index,Watcher internal-link;
```

## Components

- [[components/dt-mcp/cli-and-hooks|CLI and Hooks]] — One-shot CLI dispatch (`--check-impact`, `--validate-note`, `--coverage`, `--setup-hooks`, `--update`, `--version`, `--help`), fail-loud argument parsing, and `.claude/settings.json` hook merging.
- [[components/dt-mcp/mcp-tools|MCP Tools]] — `DoctrackMcp` `rmcp` `ServerHandler` exposing 8 index navigation, validation, coverage, and refresh planning tools plus background index build and file watching.

## Key Files

- `crates/dt-mcp/build.rs` — Embeds `GIT_HASH` at compile time.
- `crates/dt-mcp/src/main.rs` — Binary entrypoint (`require_arg`, `project_root`, `run_check_impact`, `run_validate_note`, `run_coverage`, `run_update`, `print_version`, `print_help`, `setup_hooks`).
- `crates/dt-mcp/src/tools.rs` — `DoctrackMcp` (`get_info`, `run_watcher`), input structs (`ValidateNoteInput`, `DocsForFileInput`, `ResolveSymbolInput`, `CheckImpactInput`, `SearchIndexInput`), `StaleNote`, `multi_token_score`, and the 8 `#[tool]` handlers.

## Dependencies

- **Internal**: [[features/dt-index|dt-index]], [[features/dt-watch|dt-watch]].
- **Concepts**: [[concepts/two-half-architecture|Two-Half Architecture]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]].
- **Interfaces**: [[interfaces/mcp-tool-surface|MCP Tool Surface]], [[interfaces/dt-index-api|dt-index API]].
- **Guides**: [[guides/development|Development Guide]].
- **External**: `rmcp`, `schemars`, `tokio`, `chrono`, `nucleo-matcher`, `walkdir`.

## API Surface

MCP tools: `validate_note`, `docs_for_file`, `resolve_symbol`, `check_impact`, `coverage_report`, `stale_report`, `refresh_docs`, `search_index`.
CLI flags: `--check-impact <FILE>`, `--validate-note <NOTE>`, `--coverage`, `--setup-hooks`, `--update`, `--version`/`-V`, `--help`/`-h`.

## Notes

`DoctrackMcp::new` runs `Index::build()` on `tokio::task::spawn_blocking` so the MCP stdio handshake never stalls on large repos, and polls for `.doctrack/` creation if started before `doctrack init`.
