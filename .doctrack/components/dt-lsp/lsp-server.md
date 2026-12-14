---
feature: "[[features/dt-lsp]]"
type: component
files:
  - crates/dt-lsp/build.rs
  - crates/dt-lsp/src/main.rs
  - crates/dt-lsp/src/server.rs
  - crates/dt-lsp/src/capabilities.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
implements:
  - "[[interfaces/lsp-protocol-surface|LSP Protocol Surface]]"
related:
  - "[[components/dt-lsp/hover-and-definition|Hover and Definition]]"
  - "[[components/dt-lsp/vault-diagnostics|Vault Diagnostics]]"
  - "[[components/dt-lsp/editor-navigation|Editor Navigation]]"
  - "[[components/dt-lsp/lsp-tests|LSP Tests]]"
  - "[[components/dt-watch/debounced-watcher|Debounced Watcher]]"
aliases:
  - "LSP Server"
summary: "Hosts the tower-lsp DoctrackServer, manages atomic index swapping via ArcSwap<Index>, handles workspace initialization and document lifecycle events, spawns the background file watcher, and provides the doctrack-lsp --check index inspection CLI."
---
# LSP Server

## Responsibility

Hosts the `tower-lsp` `DoctrackServer`, manages atomic index swapping via `ArcSwap<Index>`, handles workspace initialization and document lifecycle events, spawns the background file watcher, and provides the `doctrack-lsp --check` index inspection CLI.

## Internal Logic

`main` handles `--check` (`run_check`) and `--version`, or launches `LspService` with `DoctrackServer::new`. On `initialize`, `DoctrackServer` converts the workspace folder URI via `to_file_path()` (handling percent-encoded paths), finds the vault with `vault_root` from [[components/dt-index/vault-location|Vault Location]], builds the `Index`, swaps it into `ArcSwap`, and spawns `run_watcher` to publish `check_note` diagnostics as vault notes change or are removed. Incremental code changes persist back to `.doctrack/.cache/` (`symbols-v1.json`) via `Index::flush_symbol_cache` inside `tokio::task::spawn_blocking`: debounced 1s in `run_watcher` on `CodeFileChanged`/`CodeFileRemoved`, immediate on `did_save` for code files, and flushed cleanly on `shutdown`. Saving a note or code file, and the watcher's debounced flush, also write the nav cache with `dt_index::nav::write`. `server_capabilities` advertises hover, definition, references, code lens, document links, workspace symbols, the two commands from [[components/dt-lsp/editor-navigation|Editor Navigation]], and `TextDocumentSyncKind::NONE` with open/close/save notifications. `execute_command` builds a `Plan` and `run_plan` carries it out with `window/showMessageRequest` and `window/showDocument`. After `serve` returns, `main` exits the process, because blocking threads kept the runtime alive once the editor closed stdin.

```mermaid
flowchart TD
    Init[initialize] --> Path[uri.to_file_path]
    Path --> Build[Index::build]
    Build --> Swap[ArcSwap::store]
    Swap --> Watch[run_watcher]
    Watch -->|VaultNoteChanged| Pub[publish_diagnostics]
```

## Key Symbols

- `DoctrackServer` (`new`, `run_plan`, `LanguageServer` trait: `initialize`, `initialized`, `shutdown`, `hover` in `crates/dt-lsp/src/server.rs`, `goto_definition`, `references` in `crates/dt-lsp/src/server.rs`, `code_lens`, `document_link`, `symbol`, `execute_command`, `did_open`, `did_save`).
- `run_watcher`, `run_check`, `capabilities::server_capabilities`.
- `crates/dt-lsp/build.rs` embeds `GIT_HASH`.

