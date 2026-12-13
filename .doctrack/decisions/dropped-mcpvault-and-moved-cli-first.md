---
type: decision
status: accepted
date: "2026-12-10"
related_features:
  - "[[features/dt-cli]]"
  - "[[features/dt-index]]"
  - "[[features/doctrack-skill]]"
last_updated: "2026-12-10"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
aliases:
  - "Decision: Dropped mcpvault and Moved CLI-First"
summary: "doctrack v3 required two MCP servers (bitbonsai/mcpvault over npx and doctrack-mcp), a .mcp.json restart loop during doctrack init, and Claude Code-specific mcpobsidian* hook matchers."
---
# Decision: Dropped mcpvault and Moved CLI-First

## Status

**Accepted** (supersedes [[decisions/delegated-vault-io-to-mcpvault|Delegated Vault I/O to mcpvault]]).

## Context

`doctrack` v3 required two MCP servers (`bitbonsai/mcpvault` over `npx` and `doctrack-mcp`), a `.mcp.json` restart loop during `doctrack init`, and Claude Code-specific `mcp__obsidian__*` hook matchers. Every coding harness now ships capable native file read/write/edit tools, and maintaining MCP JSON schemas across harnesses introduced friction, token overhead, and Node/npm runtime requirements.

## Decision

1. Drop `bitbonsai/mcpvault` and `dt-mcp` (`rmcp`/`schemars`) completely; replace them with the standalone **`doctrack` CLI** (`crates/dt-cli`).
2. Use native harness file tools for reading/writing `.doctrack/` notes (which remains a standard Obsidian vault).
3. Close every functional gap in `doctrack` itself: full-body `search`, `mv` with backlink rewriting, `backlinks`, schema/Mermaid `validate`, `build_vault_only()` for instant vault-only commands, and `.doctrack/.cache/` (`symbols-v1.json`) for fast warm CLI and `doctrack-lsp` builds.
4. Keep `doctrack-lsp` (`crates/dt-lsp`) for editor hover, go-to-definition, and live diagnostics, and ship `doctrack migrate` to upgrade v2/v3 repos cleanly.

```mermaid
flowchart LR
    Agent[Any Coding Agent] -->|native read/write| Vault[.doctrack Vault]
    Agent -->|shell| CLI[doctrack CLI]
    CLI -->|vault-only or cached| Index[dt-index]
    Editor[Editor] -->|stdio| LSP[doctrack-lsp]
    LSP --> Index
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|--------------|
| Keep `doctrack mcp` + `doctrack-mcp` compat shim alongside CLI | Zero migration for old `.mcp.json` repos | Retains `rmcp`/`schemars`/`tokio` bloat and two invocation paths | Clean break + `doctrack migrate` is simpler to maintain |
| Keep `mcpvault` as required dependency | Reuses Obsidian app CLI wrapper | Requires Node/npx, `.mcp.json` restarts, and extra MCP token schemas | Native file tools + `doctrack mv`/`search` cover all agent workflows |
| Have CLI piggyback on `doctrack-lsp` | Reuses warm editor index | LSP stdio belongs to one editor, is absent in headless/CI shells, and lacks query verbs | `.doctrack/.cache/` gives warm speed without an editor |

## Consequences

- Works identically across any harness with shell + file tools, with zero session restarts during `doctrack init`.
- `doctrack-lsp` remains completely supported and benefits from `.doctrack/.cache/` and centralized `resolve_wikilink`.
- Existing v2/v3 repos upgrade via `doctrack migrate [--dry-run]`.
- See [[features/dt-cli|dt-cli]] and [[concepts/two-half-architecture|Two-Half Architecture]].
