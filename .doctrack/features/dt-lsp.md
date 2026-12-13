---
feature: dt-lsp
type: feature
doctrack_version: "4.1.0"
files:
  - crates/dt-lsp/build.rs
  - crates/dt-lsp/src/main.rs
  - crates/dt-lsp/src/server.rs
  - crates/dt-lsp/src/capabilities.rs
  - crates/dt-lsp/src/hover.rs
  - crates/dt-lsp/src/definition.rs
  - crates/dt-lsp/src/diagnostics.rs
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "dt-lsp compiles the doctrack-lsp binary, implementing an LSP server via tower-lsp so editors get hover doc summaries on code symbols, bidirectional go-to-definition between code and .doctrack/ notes, and live stale-reference and Obsidian-accurate wikilink diagnostics on vault notes."
---
# dt-lsp

## Purpose

`dt-lsp` compiles the `doctrack-lsp` binary, implementing an LSP server via `tower-lsp` so editors get hover doc summaries on code symbols, bidirectional go-to-definition between code and `.doctrack/` notes, and live stale-reference and Obsidian-accurate wikilink diagnostics on vault notes.

## Architecture

```mermaid
flowchart TD
    Main[LSP Server] -->|--check| Index[dt-index]
    Main -->|stdio| Server[LSP Server]
    Server -->|ArcSwap| Index
    Server --> Hover[Hover and Definition]
    Server --> Diag[Vault Diagnostics]
    Server -->|spawns| Watch[dt-watch]
    class Main,Server,Hover,Diag,Index,Watch internal-link;
```

## Components

- [[components/dt-lsp/lsp-server|LSP Server]] — `DoctrackServer`, `server_capabilities`, `ArcSwap<Index>` lifecycle, percent-decoded `to_file_path()` handling, and `--check` diagnostic CLI dump.
- [[components/dt-lsp/hover-and-definition|Hover and Definition]] — `handle_hover` and `handle_goto_definition` mapping cursor positions between source symbols and `.doctrack/` notes.
- [[components/dt-lsp/vault-diagnostics|Vault Diagnostics]] — `check_note` emitting `WARNING` diagnostics for stale file/line refs and `HINT` diagnostics for broken/ambiguous wikilinks via `resolve_wikilink`.

## Key Files

- `crates/dt-lsp/build.rs` — Embeds `GIT_HASH` at compile time.
- `crates/dt-lsp/src/main.rs` — Tokio LSP stdio loop and `--check <PROJECT>` (`run_check`) / `--version` CLI modes.
- `crates/dt-lsp/src/server.rs` — `DoctrackServer` (`new`, `LanguageServer` handlers including `goto_definition`, `did_open`, `did_save`) and `run_watcher`.
- `crates/dt-lsp/src/capabilities.rs` — `server_capabilities`.
- `crates/dt-lsp/src/hover.rs` — `handle_hover`.
- `crates/dt-lsp/src/definition.rs` — `handle_goto_definition`.
- `crates/dt-lsp/src/diagnostics.rs` — `check_note`.

## Dependencies

- **Internal**: [[features/dt-index|dt-index]], [[features/dt-watch|dt-watch]].
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]].
- **Interfaces**: [[interfaces/lsp-protocol-surface|LSP Protocol Surface]], [[interfaces/dt-index-api|dt-index API]].
- **External**: `tower-lsp`, `lsp-types`, `arc-swap`, `tokio`.

## API Surface

LSP requests/notifications: `initialize`, `initialized`, `shutdown`, `textDocument/hover`, `textDocument/definition`, `textDocument/didOpen`, `textDocument/didSave`, and `textDocument/publishDiagnostics`. CLI: `doctrack-lsp --check <PROJECT>`.

## Notes

Shares `.doctrack/.cache/` (`symbols-v1.json`) with [[features/dt-cli|dt-cli]] via `Index::build()` and uses `ArcSwap<Index>` for atomic initialization swaps.
