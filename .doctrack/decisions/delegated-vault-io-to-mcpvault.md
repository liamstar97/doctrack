---
type: decision
status: accepted
date: "2026-03-30"
related_features:
  - doctrack-skill
  - dt-mcp
last_updated: "2026-12-01"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/claude
---
# Decision: Delegated Vault I/O to mcpvault

## Status

**Accepted**

## Context

In v1.x, doctrack wrote markdown directly to `.claude_docs/` and `docs/` without Obsidian graph integration, tag management, or vault search tools. Maintaining custom vault CRUD, frontmatter patching, and Obsidian CLI wrappers inside `doctrack` duplicated existing ecosystem tooling.

## Decision

Store the knowledge graph as a standard local Obsidian vault (`.doctrack/`) and delegate vault read/write/patch/tag/search I/O to the companion `obsidian` skill (`bitbonsai/mcpvault`) configured in `.mcp.json`, while keeping `doctrack` focused on graph schema ([[features/doctrack-skill|doctrack-skill]]) and code↔doc indexing ([[features/dt-mcp|dt-mcp]]).

```mermaid
flowchart LR
    Agent[Claude Code] -->|notes / tags| Obs[mcpvault obsidian MCP]
    Agent -->|code index / validation| DT[doctrack-mcp]
    Obs --> Vault[.doctrack Vault]
    DT --> Vault
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|-------------|
| Build vault write/patch/tag tools directly into `doctrack-mcp` | Single MCP server | Reimplements Obsidian vault CRUD, frontmatter patching, and Obsidian CLI sync | Unnecessary maintenance burden |
| Keep plain markdown files with no Obsidian vault | Zero external MCP setup | Loses graph view, tag indexing, and `patch_note` workflows | Inferior navigation for large codebases |

## Consequences

- `.mcp.json` configures both `obsidian` (`npx @bitbonsai/mcpvault@latest .doctrack`) and `doctrack` (`doctrack-mcp`).
- `doctrack-mcp --setup-hooks` wires `PostToolUse` validation directly onto `mcp__obsidian__write_note|mcp__obsidian__patch_note`.
- See [[concepts/two-half-architecture|Two-Half Architecture]] and [[concepts/knowledge-graph-schema|Knowledge Graph Schema]].
