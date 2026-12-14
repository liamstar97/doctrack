---
feature: "[[features/dt-lsp]]"
type: component
files:
  - crates/dt-lsp/src/diagnostics.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-lsp/lsp-server|LSP Server]]"
depends_on:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-index/vault-validator|Vault Validator]]"
implements:
  - "[[interfaces/lsp-protocol-surface|LSP Protocol Surface]]"
aliases:
  - "Vault Diagnostics"
summary: "Turns doctrack validate issues for one vault note into LSP diagnostics, each placed on the span that holds the problem, so the editor shows the same checks as doctrack validate."
---
# Vault Diagnostics

## Responsibility

Turns the issues `doctrack validate` finds in one vault note into LSP diagnostics, so the editor and the CLI report the same problems. Each diagnostic sits on the span that holds the problem when doctrack knows it.

## Internal Logic

`check_note` calls `validate_note` from [[components/dt-index/vault-validator|Vault Validator]] and maps each issue. The range comes from the issue's span through `span_range`, or line 0 when the issue has none. Errors become `ERROR`, warnings `WARNING` and hints `HINT`. The issue kind becomes the diagnostic code in snake case, and every diagnostic carries `source: "doctrack"`.

```mermaid
flowchart TD
    Check[check_note] --> Validate[validate_note]
    Validate --> Map[span_range + severity + kind]
    Map --> Diag[Diagnostic list]
```

## Key Symbols

- `check_note` in `crates/dt-lsp/src/diagnostics.rs`.
