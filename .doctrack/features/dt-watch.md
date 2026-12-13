---
feature: dt-watch
type: feature
doctrack_version: "4.1.0"
files:
  - crates/dt-watch/src/lib.rs
  - crates/dt-watch/src/watcher.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "dt-watch provides debounced recursive filesystem watching over both .doctrack/ and the project root, keeping the shared Index current in long-lived server processes (dt-mcp and dt-lsp) and emitting typed WatchEvent notifications."
---
# dt-watch

## Purpose

`dt-watch` provides debounced recursive filesystem watching over both `.doctrack/` and the project root, keeping the shared `Index` current in long-lived server processes (`dt-mcp` and `dt-lsp`) and emitting typed `WatchEvent` notifications.

## Architecture

```mermaid
flowchart LR
    FS[Filesystem] --> Debouncer[notify_debouncer_mini]
    Debouncer --> Watcher[Debounced Watcher]
    Watcher -->|reindex_note / remove_note| Index[dt-index]
    Watcher -->|reindex_code_file / remove_code_file| Index
    Watcher -->|WatchEvent| Channel[mpsc UnboundedReceiver]
    class Watcher,Index internal-link;
```

## Components

- [[components/dt-watch/debounced-watcher|Debounced Watcher]] — Wraps `notify-debouncer-mini` (500ms debounce) on a Tokio blocking thread, filtering `.obsidian`/`.trash` churn and dispatching incremental index updates.

## Key Files

- `crates/dt-watch/src/lib.rs` — Re-exports `FileWatcher` and `WatchEvent`.
- `crates/dt-watch/src/watcher.rs` — `FileWatcher::start`, event filtering (`is_markdown`), and incremental index calls.

## Dependencies

- **Internal**: [[features/dt-index|dt-index]]; consumed by [[features/dt-cli|dt-mcp]] and [[features/dt-lsp|dt-lsp]].
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]].
- **External**: `notify`, `notify-debouncer-mini`, `tokio`, `dashmap`, `tracing`.

## API Surface

`FileWatcher::new(index, vault_root, project_root)` and `async fn start(&self) -> Result<mpsc::UnboundedReceiver<WatchEvent>>` returning `WatchEvent::{VaultNoteChanged, VaultNoteRemoved, CodeFileChanged, CodeFileRemoved}`.

## Notes

Watcher startup failures log a `warn!` and return from the background task rather than crashing the host MCP or LSP server.
