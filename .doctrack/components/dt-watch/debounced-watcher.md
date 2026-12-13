---
feature: "[[features/dt-watch]]"
type: component
files:
  - crates/dt-watch/src/lib.rs
  - crates/dt-watch/src/watcher.rs
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-lsp/lsp-server|LSP Server]]"
depends_on:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-index/vault-parser|Vault Parser]]"
  - "[[components/dt-index/symbol-extractor|Symbol Extractor]]"
related:
  - "[[concepts/incremental-reindexing|Incremental Reindexing]]"
aliases:
  - "Debounced Watcher"
summary: "Monitors .doctrack/ and the project root recursively with a 500ms debouncer, mutates the shared Index incrementally on file creation, modification, or deletion, and forwards WatchEvent messages to..."
---
# Debounced Watcher

## Responsibility

Monitors `.doctrack/` and the project root recursively with a 500ms debouncer, mutates the shared `Index` incrementally on file creation, modification, or deletion, and forwards `WatchEvent` messages to callers.

## Internal Logic

`FileWatcher::start` spawns a `tokio::task::spawn_blocking` loop backed by `notify_debouncer_mini::new_debouncer`. Vault paths are checked with `is_markdown` and `!is_vault_internal(path)` before calling `reindex_note` or `remove_note`. Source paths passing `is_supported` call `reindex_code_file` or `remove_code_file`. Any debouncer/watcher initialization error logs a warning and returns cleanly without terminating the host server.

```mermaid
flowchart TD
    Event[DebouncedEventKind::Any] --> VaultCheck{Under vault_root?}
    VaultCheck -->|yes & md & not internal| NoteUpdate[reindex_note / remove_note]
    VaultCheck -->|no & is_supported| CodeUpdate[reindex_code_file / remove_code_file]
    NoteUpdate --> Emit[Send WatchEvent]
    CodeUpdate --> Emit
```

## Key Symbols

- `FileWatcher` (`new`, `start`).
- `WatchEvent` (`VaultNoteChanged`, `VaultNoteRemoved`, `CodeFileChanged`, `CodeFileRemoved`).
- Helper: `is_markdown`.

## Relationships

- **Parent feature**: [[features/dt-watch|dt-watch]]
- **Calls**: [[components/dt-index/index-store|Index Store]], [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]]
- **Consumed by**: [[components/dt-lsp/lsp-server|LSP Server]]
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]]
