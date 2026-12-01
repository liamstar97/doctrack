---
type: interface
implementors:
  - dt-index
consumers:
  - dt-watch
  - dt-mcp
  - dt-lsp
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/interface
  - doctrack/status/active
  - doctrack/audience/claude
---
# Interface: dt-index API

## Contract

```mermaid
classDiagram
    class Index {
        +DashMap code_symbols
        +DashMap vault_notes
        +DashMap sym_to_docs
        +DashMap doc_to_syms
        +DashMap file_lookup
        +DashMap symbol_names
        +build() Result
        +reindex_note(path) Result
        +remove_note(path)
        +reindex_code_file(path) Result
        +remove_code_file(path)
        +resolve_file_ref(file_ref) Vec
        +docs_for_symbol(file, name) Vec
        +verified_docs_for_symbol(file, name) Vec
        +definitions_of(name) Vec
        +symbols_for_note(note_path) Vec
    }
```

## Implementors

- [[features/dt-index|dt-index]] — Implemented in [[components/dt-index/index-store|Index Store]], [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]], and [[components/dt-index/doc-matcher|Doc Matcher]].

## Consumers

- [[features/dt-watch|dt-watch]] — Calls `reindex_note`, `remove_note`, `reindex_code_file`, and `remove_code_file` on debounced FS events.
- [[features/dt-mcp|dt-mcp]] — Wraps `Arc<Index>` to serve MCP tools and one-shot CLI diagnostics.
- [[features/dt-lsp|dt-lsp]] — Wraps `Arc<ArcSwap<Index>>` for hover, go-to-definition, and vault diagnostics.

## Validation rules

- `dt-index` must remain completely decoupled from `rmcp`, `tower-lsp`, and `notify`.
- Factual consumers must use `verified_docs_for_symbol` or `MatchConfidence::is_verified()` rather than counting `Fuzzy` guesses; see [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]].
- Incremental callers must use `reindex_*`/`remove_*` rather than mutating maps directly so `sym_to_docs` and `doc_to_syms` stay symmetrical; see [[concepts/incremental-reindexing|Incremental Reindexing]].
