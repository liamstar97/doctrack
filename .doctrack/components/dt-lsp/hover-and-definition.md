---
feature: "[[features/dt-lsp]]"
type: component
files:
  - crates/dt-lsp/src/hover.rs
  - crates/dt-lsp/src/definition.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-lsp/lsp-server|LSP Server]]"
depends_on:
  - "[[components/dt-index/index-store|Index Store]]"
implements:
  - "[[interfaces/lsp-protocol-surface|LSP Protocol Surface]]"
related:
  - "[[concepts/tiered-confidence-matching|Tiered Confidence Matching]]"
aliases:
  - "Hover and Definition"
summary: "Implements bidirectional IDE navigation in dt-lsp: handle_hover displays vault note summaries over code symbols and linked symbols over vault notes, while handle_goto_definition jumps between code..."
---
# Hover and Definition

## Responsibility

Implements bidirectional IDE navigation in `dt-lsp`: `handle_hover` displays vault note summaries over code symbols and linked symbols over vault notes, while `handle_goto_definition` jumps between code definitions and `.doctrack/` markdown notes.

## Internal Logic

Both handlers decode the LSP `Url` via `to_file_path()` and check whether the cursor is in an indexed code file or inside `index.vault_root`. On code files, they match cursor line against symbol `[start_line, end_line]` spans and query `docs_for_symbol`, labeling unverified `Fuzzy` matches explicitly as `_(fuzzy match)_`. On vault notes, `handle_goto_definition` resolves `file_refs` through `Index::resolve_file_ref` so relative, partial, and bare filenames all jump cleanly.

```mermaid
flowchart LR
    Cursor[Cursor URI + Position] --> IsCode{Code file?}
    IsCode -->|yes| Syms[Match symbol span -> docs_for_symbol]
    IsCode -->|no, in vault| Note[symbols_for_note / resolve_file_ref]
```

## Key Symbols

- `handle_hover` (`crates/dt-lsp/src/hover.rs`).
- `handle_goto_definition` (`crates/dt-lsp/src/definition.rs`).

## Relationships

- **Parent feature**: [[features/dt-lsp|dt-lsp]]
- **Called by**: [[components/dt-lsp/lsp-server|LSP Server]]
- **Uses**: [[components/dt-index/index-store|Index Store]]
- **Interfaces**: [[interfaces/lsp-protocol-surface|LSP Protocol Surface]]
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
