---
feature: doctrack-skill
type: feature
doctrack_version: "3.0.0"
files:
  - skills/doctrack/SKILL.md
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/claude
---
# doctrack-skill

## Purpose

`skills/doctrack/SKILL.md` is the behavioral specification for Claude Code. It defines the `.doctrack/` knowledge graph schema, controlled `doctrack/` tag taxonomy, Mermaid diagram conventions, resumable 4-phase project initialization workflow, session-start orientation, and incremental `doctrack refresh` workflow.

## Architecture

```mermaid
flowchart TD
    Init[Session Init] --> Check[Verify mcpvault and dt-mcp]
    Check --> Orient[Read _project.md]
    Orient --> Refresh[dt-mcp refresh_docs]
    Refresh --> Write[Delegate I/O to mcpvault]
    class Refresh,Check internal-link;
```

## Key Files

- `skills/doctrack/SKILL.md` — Complete skill prompt (`metadata.version: "3.0.0"`), note templates, tag taxonomy, MCP integration instructions, and v1/v2 → v3 migration guides.

## Dependencies

- **Internal**: Integrates with [[features/dt-mcp|dt-mcp]] (`mcp__doctrack__*` tools) and [[features/vault-evaluator|vault-evaluator]] (which scores adherence to the skill rules).
- **Concepts**: [[concepts/two-half-architecture|Two-Half Architecture]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]].
- **Decisions**: [[decisions/delegated-vault-io-to-mcpvault|Delegated Vault I/O to mcpvault]], [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]].
- **Interfaces**: [[interfaces/mcp-tool-surface|MCP Tool Surface]].
- **Guides**: [[guides/benchmarking|Benchmarking Guide]].

## API Surface

User triggers: `"doctrack init"`, `"doctrack refresh"`, `"refresh docs"`, `"update docs"`, `"sync docs"`, `"initialize docs"`, and proactive post-edit updates.

## Notes

`SKILL.md` performs no direct I/O; vault mutations are delegated to the companion `obsidian` skill (`bitbonsai/mcpvault`), while code↔doc verification uses `doctrack-mcp`.
