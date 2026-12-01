---
type: reference
original_path: README.md
files:
  - README.md
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/claude
---
# README Reference

Imported reference summary of `README.md` (unfrozen as of 2026-11-30; see [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]]).

## Overview

`README.md` documents Doctrack's end-user capabilities, installation, and vault layout:

- **Skill installation**: Copy `skills/doctrack/` into project-local `.claude/skills/` (recommended) or `~/.claude/skills/`.
- **Companion binaries**: Optional Rust binaries installed via Cargo (`dt-mcp` producing `doctrack-mcp`, and `dt-lsp` producing `doctrack-lsp`) providing tree-sitter indexing across Rust, TypeScript, JavaScript, Python, Go, Java, C, and C++.
- **Knowledge graph node types**: Features, Components, Concepts, Decisions, Interfaces, Guides, Specs, and References stored in `.doctrack/` and connected via `[[wikilinks]]` and Mermaid diagrams.
- **Dependencies**: Delegates Obsidian vault I/O to `bitbonsai/mcpvault` via `.mcp.json` and uses `doctrack-mcp` for bidirectional symbol↔note indexing.

## Related notes

- [[features/doctrack-skill|doctrack-skill]]
- [[features/dt-mcp|dt-mcp]]
- [[features/dt-lsp|dt-lsp]]
- [[concepts/two-half-architecture|Two-Half Architecture]]
- [[references/contributing|Contributing Guide]]
