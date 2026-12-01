---
type: interface
implementors:
  - dt-mcp
consumers:
  - doctrack-skill
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/interface
  - doctrack/status/active
  - doctrack/audience/claude
---
# Interface: MCP Tool Surface

## Contract

`doctrack-mcp` exposes 8 read-only MCP tools over stdio (`rmcp` `ServerHandler`) configured in `.mcp.json` using `DOCTRACK_ROOT` (or working directory).

```mermaid
classDiagram
    class DoctrackMcp {
        +validate_note(note) String
        +docs_for_file(file) String
        +resolve_symbol(name) String
        +check_impact(file) String
        +refresh_docs() String
        +coverage_report() String
        +stale_report() String
        +search_index(query) String
    }
```

## Implementors

- [[features/dt-mcp|dt-mcp]] — Implemented in [[components/dt-mcp/mcp-tools|MCP Tools]] backed by [[interfaces/dt-index-api|dt-index API]].

## Consumers

- [[features/doctrack-skill|doctrack-skill]] — Directs Claude Code to call `docs_for_file` before editing code, `check_impact` after editing code, `resolve_symbol` before writing notes, `validate_note` after writing notes, and `refresh_docs` at session start or batch updates.

## Validation rules

- `validate_note` expects a vault-relative note path (within `.doctrack/`).
- `docs_for_file` and `check_impact` accept project-relative paths.
- Tools return markdown reports today (see item B3 in [[references/analysis-backlog|Repository Analysis & Open Backlog]] regarding structured output).
- `refresh_docs` is idempotent: returns `"All documentation is up to date. No refresh needed."` when no stale notes, undocumented code files, or un-imported markdown docs remain.
