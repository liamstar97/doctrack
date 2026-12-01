---
feature: dt-index
type: component
files:
  - crates/dt-index/src/index.rs
  - crates/dt-index/src/lib.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# Index Store

## Responsibility

Owns the thread-safe concurrent `Index` state (`DashMap` tables), executes full four-phase project builds, resolves relative/bare/abbreviated file references, and performs deadlock-free incremental relinking and removal.

## Internal Logic

`Index::build` runs `build_file_lookup`, `parse_vault`, `collect_code_files` (bounded by `max_indexed_files` / `DEFAULT_MAX_INDEXED_FILES`), `extract_symbols`, and `link_all`. On incremental updates (`reindex_note`, `remove_note`, `reindex_code_file`, `remove_code_file`), `set_symbols`, `unlink_note`, and `relink_notes_for_file` keep `code_symbols`, `symbol_names`, `sym_to_docs`, and `doc_to_syms` consistent without holding `DashMap` shard locks across writes.

```mermaid
flowchart TD
    Build[Index::build] --> Lookup[build_file_lookup]
    Lookup --> Collect[collect_code_files]
    Collect --> Set[set_symbols]
    Reindex[reindex_note / reindex_code_file] --> Unlink[unlink_note]
    Unlink --> Relink[relink_notes_for_file]
```

## Key Symbols

- `Index` (`new`), `SymbolId`, `DocLink`, `SymbolRef`, `MatchConfidence` (`Exact`, `Strong`, `Fuzzy`, `is_verified`, `Display::fmt`).
- Resolution & query methods: `resolve_file_ref`, `resolve_abbreviated_path`, `docs_for_symbol`, `verified_docs_for_symbol`, `definitions_of`, `symbols_for_note`.
- Incremental methods: `set_symbols`, `unlink_note`, `reindex_note`, `remove_note`, `reindex_code_file`, `remove_code_file`, `relink_notes_for_file`.
- Limits: `DEFAULT_MAX_INDEXED_FILES`, `max_indexed_files`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Delegates to**: [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]], [[components/dt-index/doc-matcher|Doc Matcher]]
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
- **Decisions**: [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]], [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]]
