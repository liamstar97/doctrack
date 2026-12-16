---
feature: "[[features/dt-lsp]]"
type: component
files:
  - crates/dt-lsp/src/hover.rs
  - crates/dt-lsp/src/definition.rs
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
  - "[[components/dt-lsp/editor-navigation|Editor Navigation]]"
implements:
  - "[[interfaces/lsp-protocol-surface|LSP Protocol Surface]]"
related:
  - "[[concepts/tiered-confidence-matching|Tiered Confidence Matching]]"
aliases:
  - "Hover and Definition"
summary: "Hover and go-to-definition in doctrack-lsp: from a symbol's declaration name in code, compact links to the notes that name it; from a code ref in a note, its status and its place in the code."
---
# Hover and Definition

## Responsibility

Hover and go-to-definition in `doctrack-lsp`. In code, hover shows compact links to the notes that name the symbol whose declaration name is under the cursor, and definition jumps to them. In a note, hover on a code ref shows whether it resolves, and definition jumps to the code.

## Internal Logic

In code, `handle_hover` looks up the symbol whose declaration name covers the cursor via `symbol_at` (with exclusive end). It fetches naming notes via `naming` and renders compact links with `format_note_item`, showing one line for a single note or a list capped at `MAX_HOVER_NOTES` (3) with an overflow count. The hover range covers `name_range`. Cursors outside a symbol's declaration name, inside function bodies, or on symbols without naming notes return nothing. `handle_goto_definition` from code uses `symbol_at` with an inclusive end so cursors immediately after the name still jump to mentions via `mentions`.

In a note, both handlers find the ref under the cursor with `ref_at`. `note_hover` shows the ref's state from [[components/dt-index/code-navigation|Code Navigation]]: resolved with its `file:line`, moved, ambiguous with each candidate, missing or stale. Cursors outside a code ref in a note return nothing. Definition follows resolved, moved and ambiguous targets with `followable`.

```mermaid
flowchart LR
    Cursor[Cursor URI + Position] --> IsCode{Code file?}
    IsCode -->|yes| Syms[symbol_at -> naming notes]
    IsCode -->|no, in vault| Ref[ref_at -> resolve_ref]
```

## Key Symbols

- `handle_hover`, `note_hover`, `format_note_item` and `MAX_HOVER_NOTES` in `crates/dt-lsp/src/hover.rs`.
- `handle_goto_definition` in `crates/dt-lsp/src/definition.rs`.
