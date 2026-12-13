---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/index.rs
  - crates/dt-index/src/lib.rs
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
related:
  - "[[components/dt-index/vault-parser|Vault Parser]]"
  - "[[components/dt-index/symbol-extractor|Symbol Extractor]]"
  - "[[components/dt-index/doc-matcher|Doc Matcher]]"
  - "[[components/dt-index/symbol-cache|Symbol Cache]]"
  - "[[concepts/incremental-reindexing|Incremental Reindexing]]"
  - "[[concepts/tiered-confidence-matching|Tiered Confidence Matching]]"
  - "[[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]]"
  - "[[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]"
aliases:
  - "Index Store"
summary: "Owns the thread-safe concurrent Index state (DashMap tables), executes full or vault-only project builds, caches tree-sitter results via Symbol Cache, resolves file references and Obsidian..."
---
# Index Store

## Responsibility

Owns the thread-safe concurrent `Index` state (`DashMap` tables), executes full or vault-only project builds, caches tree-sitter results via [[components/dt-index/symbol-cache|Symbol Cache]], resolves file references and Obsidian wikilinks (`WikilinkResolution`, `backlinks_for_note`), and performs deadlock-free incremental relinking and removal.

## Internal Logic

`Index::build` runs `build_file_lookup`, `parse_vault`, `collect_code_files` (bounded by `max_indexed_files` / `DEFAULT_MAX_INDEXED_FILES`), cache-backed `extract_symbols`, and `link_all`. `build_vault_only` stops after `parse_vault` for instant CLI validation, wikilink checks, `mv`, and `migrate`. `resolve_wikilink` checks exact paths, case-insensitive relative paths, bare/suffix stems, and note titles, distinguishing `Resolved`, `Ambiguous`, and `Broken`.

```mermaid
flowchart TD
    Build[Index::build] --> Lookup[build_file_lookup]
    VaultOnly[Index::build_vault_only] --> Lookup
    Lookup --> Collect[collect_code_files]
    Collect --> Cache[SymbolCache]
    Cache --> Set[set_symbols]
    Reindex[reindex_note / reindex_code_file] --> Unlink[unlink_note]
    Unlink --> Relink[relink_notes_for_file]
```

## Key Symbols

- `Index` (`new`, `build`, `build_vault_only`), `SymbolId`, `DocLink`, `SymbolRef`, `MatchConfidence` (`Exact`, `Strong`, `Fuzzy`, `is_verified`, `Display::fmt`), `WikilinkResolution` (`Resolved`, `Ambiguous`, `Broken`), plus `cache` and `validate` re-exports in `crates/dt-index/src/lib.rs`.
- Resolution & query methods: `resolve_file_ref`, `resolve_abbreviated_path`, `resolve_wikilink`, `backlinks_for_note`, `docs_for_symbol`, `verified_docs_for_symbol`, `definitions_of`, `symbols_for_note`.
- Incremental methods: `set_symbols`, `unlink_note`, `reindex_note`, `remove_note`, `reindex_code_file`, `remove_code_file`, `relink_notes_for_file`, `flush_symbol_cache`.
- Limits: `DEFAULT_MAX_INDEXED_FILES`, `max_indexed_files`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Delegates to**: [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]], [[components/dt-index/doc-matcher|Doc Matcher]], [[components/dt-index/symbol-cache|Symbol Cache]]
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
- **Decisions**: [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]], [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]]
