---
type: concept
related_features:
  - "[[features/doctrack-skill]]"
  - "[[features/dt-cli]]"
  - "[[features/dt-lsp]]"
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Two-Half Architecture"
summary: "Doctrack splits into a portable prompt skill that says what to document and Rust binaries (the doctrack CLI and doctrack-lsp, backed by dt-index) that do the indexing, so any agent or editor works without an MCP server."
---
# Two-Half Architecture

## What it is

Doctrack splits responsibilities across a portable prompt skill (`skills/doctrack/SKILL.md` + `references/`, defining *what* to document via native file read/write tools) and companion Rust binaries (`doctrack` CLI and `doctrack-lsp`) backed by `dt-index` and `.doctrack/.cache/` so any coding agent or editor works with zero external MCP dependencies.

## Where it appears

```mermaid
graph LR
    C[Two-Half Architecture] --> F1[doctrack-skill]
    C --> F2[dt-cli]
    C --> F3[dt-lsp]
    class C,F1,F2,F3 internal-link;
```

- [[features/doctrack-skill|doctrack-skill]] — Instructs coding agents when to read/write `.doctrack/` directly and when to run `doctrack` CLI commands.
- [[features/dt-cli|dt-cli]] — Supplies code↔doc index intelligence (`refresh`, `impact`, `docs`, `resolve`, `search`), schema validation (`validate`), safe note moves (`mv`), hook setup, and `migrate`.
- [[features/dt-lsp|dt-lsp]] — Surfaces the same `dt-index` graph inside editors without duplicating parsing or wikilink resolution.

## Key decisions

- [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]]
- [[decisions/adopted-agents-md-and-agent-skills-standard|Adopted AGENTS.md and Agent Skills Standard]]
- [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]]
