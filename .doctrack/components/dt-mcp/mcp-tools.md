---
feature: dt-mcp
type: component
files:
  - crates/dt-mcp/src/tools.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# MCP Tools

## Responsibility

Implements `DoctrackMcp` (the `rmcp` `ServerHandler`), managing background index construction and file watching while exposing 8 MCP tools for note validation, symbol resolution, impact analysis, coverage reporting, refresh planning, and fuzzy search.

## Internal Logic

`DoctrackMcp::new` builds the `Index` on `tokio::task::spawn_blocking` if `.doctrack/` exists and spawns `run_watcher` (which polls for `.doctrack/` creation if missing, then starts `FileWatcher`). Tools filter coverage and impact through `verified_docs_for_symbol` and `is_verified()`, while `docs_for_file` segregates fuzzy matches into a separate hint section. `refresh_docs` compares file UTC mtimes against `last_updated`, checks symbol drift via `mentions_identifier`, reports undocumented files, and scans the project for un-imported markdown/README docs.

```mermaid
flowchart TD
    New[DoctrackMcp::new] --> SpawnBuild[spawn_blocking Index::build]
    New --> SpawnWatch[run_watcher]
    Client[MCP Client] --> Tools[validate_note / docs_for_file / resolve_symbol / check_impact / coverage_report / stale_report / refresh_docs / search_index]
    Tools --> Index[dt-index]
```

## Key Symbols

- Server & input schemas: `DoctrackMcp` (`get_info`), `ValidateNoteInput`, `DocsForFileInput`, `ResolveSymbolInput`, `CheckImpactInput`, `SearchIndexInput`.
- Tool methods: `validate_note`, `docs_for_file`, `resolve_symbol`, `check_impact`, `coverage_report`, `stale_report`, `refresh_docs` (building prioritized `StaleNote` plans), `search_index`.
- Search scoring helper: `multi_token_score`.

## Relationships

- **Parent feature**: [[features/dt-mcp|dt-mcp]]
- **Launched by**: [[components/dt-mcp/cli-and-hooks|CLI and Hooks]]
- **Uses**: [[components/dt-index/index-store|Index Store]], [[components/dt-watch/debounced-watcher|Debounced Watcher]]
- **Interfaces**: [[interfaces/mcp-tool-surface|MCP Tool Surface]]
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/two-half-architecture|Two-Half Architecture]]
