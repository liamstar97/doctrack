---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/cache.rs
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-cli/commands|CLI Commands]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
related:
  - "[[concepts/incremental-reindexing|Incremental Reindexing]]"
aliases:
  - "Symbol Cache"
summary: "Persists tree-sitter symbol extraction results per source file in .doctrack/.cache/ (symbols-v1.json) keyed by (mtime_secs, mtime_nanos, size) so warm doctrack CLI and doctrack-lsp builds skip..."
---
# Symbol Cache

## Responsibility

Persists tree-sitter symbol extraction results per source file in `.doctrack/.cache/` (`symbols-v1.json`) keyed by `(mtime_secs, mtime_nanos, size)` so warm `doctrack` CLI and `doctrack-lsp` builds skip unchanged files.

## Internal Logic

`SymbolCache::load` reads `symbols-v1.json` from `.doctrack/.cache/` and rejects missing, corrupt, `CACHE_SCHEMA_VERSION`-mismatched, or `doctrack_version`-mismatched files by returning an empty `SymbolCache` (`Default::default`). During `Index::build()`, `file_stamp` reads each file's nanosecond mtime and byte length; hits populate `Index` immediately via `set_symbols`, while misses trigger tree-sitter extraction and an atomic temp-file + `rename` write in `SymbolCache::save`. `SymbolCache::inspect` checks schema/version validity and per-file `fresh_files` vs `stale_files` counts without parsing source files, and `SymbolCache::clear` removes `.doctrack/.cache/` while reporting freed bytes.

```mermaid
flowchart LR
    File[Source File] --> Stamp[file_stamp]
    Stamp --> Lookup[SymbolCache::get]
    Lookup -->|hit| Set[Index::set_symbols]
    Lookup -->|miss| Parse[extract_symbols]
    Parse --> Save[SymbolCache::save atomic rename]
```

## Key Symbols

- `SymbolCache` (`new`, `load`, `get`, `save`, `inspect`, `clear`), `CacheStatus`, `CacheClearResult`, `cache_dir`, `cache_file_path`, `CachedFile`, `CACHE_SCHEMA_VERSION`, `file_stamp`, `CACHE_DIR_NAME`, `CACHE_FILE_NAME`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Used by**: [[components/dt-index/index-store|Index Store]], [[components/dt-cli/commands|CLI Commands]]
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]]
