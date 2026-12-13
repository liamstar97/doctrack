---
type: interface
implementors:
  - dt-index
consumers:
  - dt-watch
  - dt-cli
  - dt-lsp
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/interface
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Interface: dt-index API"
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
        +build_vault_only() Result
        +reindex_note(path) Result
        +remove_note(path)
        +reindex_code_file(path) Result
        +remove_code_file(path)
        +flush_symbol_cache()
        +resolve_file_ref(file_ref) Vec
        +resolve_wikilink(link) WikilinkResolution
        +backlinks_for_note(target) Vec
        +docs_for_symbol(file, name) Vec
        +verified_docs_for_symbol(file, name) Vec
        +definitions_of(name) Vec
        +symbols_for_note(note_path) Vec
    }
```

## Implementors

- [[features/dt-index|dt-index]] — Implemented in [[components/dt-index/index-store|Index Store]], [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]], [[components/dt-index/doc-matcher|Doc Matcher]], [[components/dt-index/symbol-cache|Symbol Cache]], and [[components/dt-index/vault-validator|Vault Validator]].

## Consumers

- [[features/dt-watch|dt-watch]] — Calls `reindex_note`, `remove_note`, `reindex_code_file`, and `remove_code_file` on debounced FS events.
- [[features/dt-cli|dt-cli]] — Wraps `Index` for CLI queries, `validate_vault`, `backlinks_for_note`, `mv`, and `migrate`.
- [[features/dt-lsp|dt-lsp]] — Wraps `Arc<ArcSwap<Index>>` for hover, go-to-definition, and vault diagnostics via `resolve_wikilink`.

## Validation rules

- `dt-index` must remain decoupled from CLI argument parsing, `tower-lsp`, and `notify`.
- Factual consumers must use `verified_docs_for_symbol` or `MatchConfidence::is_verified()` rather than counting `Fuzzy` guesses; see [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]].
- Incremental callers must use `reindex_*`/`remove_*` rather than mutating maps directly; see [[concepts/incremental-reindexing|Incremental Reindexing]].
