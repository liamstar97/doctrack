---
feature: dt-lsp
type: component
files:
  - crates/dt-lsp/build.rs
  - crates/dt-lsp/src/main.rs
  - crates/dt-lsp/src/server.rs
  - crates/dt-lsp/src/capabilities.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# LSP Server

## Responsibility

Hosts the `tower-lsp` `DoctrackServer`, manages atomic index swapping via `ArcSwap<Index>`, handles workspace initialization and document lifecycle events, spawns the background file watcher, and provides the `doctrack-lsp --check` index inspection CLI.

## Internal Logic

`main` handles `--check` (`run_check`) and `--version`, or launches `LspService` with `DoctrackServer::new`. On `initialize`, `DoctrackServer` converts the workspace folder URI via `to_file_path()` (handling percent-encoded paths), builds the `Index`, swaps it into `ArcSwap`, and spawns `run_watcher` to publish `check_note` diagnostics as vault notes change or are removed. `server_capabilities` advertises hover, go-to-definition, and `TextDocumentSyncKind::NONE` with open/close/save notifications.

```mermaid
flowchart TD
    Init[initialize] --> Path[uri.to_file_path]
    Path --> Build[Index::build]
    Build --> Swap[ArcSwap::store]
    Swap --> Watch[run_watcher]
    Watch -->|VaultNoteChanged| Pub[publish_diagnostics]
```

## Key Symbols

- `DoctrackServer` (`new`, `LanguageServer` trait: `initialize`, `initialized`, `shutdown`, `hover`, `goto_definition`, `did_open`, `did_save`).
- `run_watcher`, `run_check`, `capabilities::server_capabilities`.
- `crates/dt-lsp/build.rs` embeds `GIT_HASH`.

## Relationships

- **Parent feature**: [[features/dt-lsp|dt-lsp]]
- **Delegates to**: [[components/dt-lsp/hover-and-definition|Hover and Definition]], [[components/dt-lsp/vault-diagnostics|Vault Diagnostics]], [[components/dt-watch/debounced-watcher|Debounced Watcher]]
- **Interfaces**: [[interfaces/lsp-protocol-surface|LSP Protocol Surface]]
