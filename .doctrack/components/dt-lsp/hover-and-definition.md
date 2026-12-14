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
summary: "Hover and go-to-definition in doctrack-lsp: from code, the notes that name a symbol; from a code ref in a note, its status and its place in the code."
---
# Hover and Definition

## Responsibility

Hover and go-to-definition in `doctrack-lsp`. In code, hover lists the notes that name the symbol under the cursor, and definition jumps to them. In a note, hover on a code ref shows whether it resolves, and definition jumps to the code.

## Internal Logic

In code, `handle_hover` takes the innermost symbol around the cursor from `symbols_at` that has naming notes, and shows each note with its line and Open and Obsidian links from `note_links`. The hover range covers the symbol's name. With no symbol around the cursor, `file_hover` lists the notes for the whole file. A symbol that no note names gets no hover. `handle_goto_definition` from code goes to the mention in each note, using `mentions`, so whole-file notes count there.

In a note, both handlers find the ref under the cursor with `ref_at`. `note_hover` shows the ref's state from [[components/dt-index/code-navigation|Code Navigation]]: resolved with its `file:line`, moved, ambiguous with each candidate, missing or stale. Outside a ref, hover lists the note's linked symbols. Definition follows resolved, moved and ambiguous targets with `followable`.

```mermaid
flowchart LR
    Cursor[Cursor URI + Position] --> IsCode{Code file?}
    IsCode -->|yes| Syms[symbols_at -> naming notes]
    IsCode -->|no, in vault| Ref[ref_at -> resolve_ref]
```

## Key Symbols

- `handle_hover`, `file_hover`, `note_hover` and `linked_symbols` in `crates/dt-lsp/src/hover.rs`.
- `handle_goto_definition` in `crates/dt-lsp/src/definition.rs`.
