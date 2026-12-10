---
feature: dt-index
type: component
files:
  - crates/dt-index/src/validate.rs
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
---
# Vault Validator

## Responsibility

Provides shared, machine-readable vault note validation (`validate_note` and `validate_vault`) covering stale/ambiguous file references, line-bound checks, Obsidian-accurate wikilinks, `doctrack/` tag taxonomy, and Mermaid diagram hygiene.

## Internal Logic

`validate_note` inspects a `VaultNote` against `Index`: file refs resolve via `resolve_file_ref`, wikilinks via `resolve_wikilink`, tags via `check_tags` (accepting `doctrack/audience/agent`, `human`, `machine`, and legacy `claude`, while flagging missing categories or stray non-`doctrack/` tags), and fenced Mermaid blocks via `check_mermaid` + `contains_hex_color` (flagging `[[wikilinks]]` and `#hex` colors).

```mermaid
flowchart TD
    Note[VaultNote] --> Refs[resolve_file_ref]
    Note --> Links[resolve_wikilink]
    Note --> Tags[check_tags]
    Note --> Mermaid[check_mermaid + contains_hex_color]
    Refs --> Out[NoteValidation]
    Links --> Out
    Tags --> Out
    Mermaid --> Out
```

## Key Symbols

- `IssueSeverity` (`Error`, `Warning`), `IssueKind`, `ValidationIssue`, `NoteValidation` (`has_errors`, `has_issues`).
- Functions: `validate_note`, `validate_vault`, `check_tags`, `check_mermaid`, `contains_hex_color`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Used by**: [[components/dt-cli/commands|CLI Commands]], [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]], [[components/dt-index/index-store|Index Store]]
- **Concepts**: [[concepts/knowledge-graph-schema|Knowledge Graph Schema]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]], [[interfaces/cli-surface|CLI Surface]]
