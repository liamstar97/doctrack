---
type: concept
related_features:
  - doctrack-skill
  - dt-mcp
  - dt-lsp
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/claude
---
# Two-Half Architecture

## What it is

Doctrack splits responsibilities across a declarative prompt skill (`skills/doctrack/SKILL.md`, defining *what* to document), an external Obsidian MCP server (`bitbonsai/mcpvault`, handling vault note I/O), and companion Rust binaries (`doctrack-mcp` and `doctrack-lsp`) that maintain a tree-sitter code↔doc index so agents and editors verify links rather than guessing.

## Where it appears

```mermaid
graph LR
    C[Two-Half Architecture] --> F1[doctrack-skill]
    C --> F2[dt-mcp]
    C --> F3[dt-lsp]
    class C,F1,F2,F3 internal-link;
```

- [[features/doctrack-skill|doctrack-skill]] — Instructs Claude when to read/write notes and when to call `mcp__doctrack__*` vs `mcp__obsidian__*`.
- [[features/dt-mcp|dt-mcp]] — Supplies read-only code↔doc index intelligence (`refresh_docs`, `check_impact`, `validate_note`) and Claude Code hooks.
- [[features/dt-lsp|dt-lsp]] — Surfaces the same index inside editors without duplicating parsing or matching logic.

## Key decisions

- [[decisions/delegated-vault-io-to-mcpvault|Delegated Vault I/O to mcpvault]]
- [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]]
