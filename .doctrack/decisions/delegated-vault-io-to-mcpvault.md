---
type: decision
status: superseded
superseded_by: dropped-mcpvault-and-moved-cli-first
date: "2026-03-30"
related_features:
  - "[[features/doctrack-skill]]"
  - "[[features/dt-cli]]"
last_updated: "2026-12-10"
tags:
  - doctrack/type/decision
  - doctrack/status/deprecated
  - doctrack/audience/agent
aliases:
  - "Decision: Delegated Vault I/O to mcpvault"
summary: "Store the knowledge graph as a standard local Obsidian vault (.doctrack/) and delegate vault read/write/patch/tag/search I/O to the companion obsidian skill (bitbonsai/mcpvault) configured in .mcp.json."
---
# Decision: Delegated Vault I/O to mcpvault

## Status

**Superseded by [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]]** (v4.0.0, 2026-12-10).

## Context

In v1.x, doctrack wrote markdown directly to `.claude_docs/` and `docs/` without Obsidian graph integration, tag management, or vault search tools. In v2/v3, doctrack delegated vault read/write/tag operations to the external `bitbonsai/mcpvault` MCP server.

## Decision (Historical)

Store the knowledge graph as a standard local Obsidian vault (`.doctrack/`) and delegate vault read/write/patch/tag/search I/O to the companion `obsidian` skill (`bitbonsai/mcpvault`) configured in `.mcp.json`.

```mermaid
flowchart LR
    Agent[Agent] -->|notes / tags| Obs[mcpvault obsidian MCP]
    Agent -->|code index / validation| DT[doctrack-mcp]
    Obs --> Vault[.doctrack Vault]
    DT --> Vault
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected (at the time) |
|-------------|------|------|---------------------------|
| Build vault write/patch/tag tools into `doctrack-mcp` | Single MCP server | Reimplemented Obsidian CRUD and frontmatter patching | Unnecessary maintenance burden |
| Keep plain markdown files with no Obsidian vault | Zero external MCP setup | Lost graph view and Obsidian navigation | Inferior navigation for large codebases |

## Consequences

- Superseded in v4.0.0 because modern coding agents already have native file read/write tools, `mcpvault` added Node/MCP restart friction and schema bloat, and `doctrack` CLI now covers validation, full-body search, and `mv` with backlink rewriting directly.
- See [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]] and [[concepts/two-half-architecture|Two-Half Architecture]].
