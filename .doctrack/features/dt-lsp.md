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
  - crates/dt-lsp/src/nav.rs
  - crates/dt-lsp/src/lens.rs
  - crates/dt-lsp/src/references.rs
  - crates/dt-lsp/src/links.rs
  - crates/dt-lsp/src/symbols.rs
  - crates/dt-lsp/src/commands.rs
  - crates/dt-lsp/src/test_support.rs
  - crates/dt-lsp/tests/protocol.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "dt-lsp builds doctrack-lsp, a tower-lsp server that links code and .doctrack/ notes both ways: hover, definition, references, code lens, clickable refs, note search, open in Obsidian, and validate diagnostics."
---
# dt-lsp

## Purpose

`dt-lsp` builds the `doctrack-lsp` binary, a `tower-lsp` server that links code and `.doctrack/` notes both ways. Editors get hover, definition and references across code and notes, a code lens with note counts, clickable code refs in notes, note search, commands that open notes in the editor or Obsidian, and the same diagnostics as `doctrack validate`.

## Architecture

```mermaid
flowchart TD
    Main[LSP Server] -->|--check| Index[dt-index]
    Main -->|stdio| Server[LSP Server]
    Server -->|ArcSwap| Index
    Server --> Hover[Hover and Definition]
    Server --> Diag[Vault Diagnostics]
    Server --> Nav[Editor Navigation]
    Server -->|spawns| Watch[dt-watch]
    class Main,Server,Hover,Diag,Nav,Index,Watch internal-link;
```

## Components

- [[components/dt-lsp/lsp-server|LSP Server]] — `DoctrackServer`, `server_capabilities`, `ArcSwap<Index>` lifecycle, percent-decoded `to_file_path()` handling, and `--check` diagnostic CLI dump.
- [[components/dt-lsp/hover-and-definition|Hover and Definition]] — `handle_hover` and `handle_goto_definition` mapping cursor positions between source symbols and `.doctrack/` notes.
- [[components/dt-lsp/editor-navigation|Editor Navigation]] — `handle_code_lens`, `handle_references`, `handle_document_link`, `handle_workspace_symbol` and the open commands.
- [[components/dt-lsp/vault-diagnostics|Vault Diagnostics]] — `check_note` mapping `validate_note` issues to diagnostics on their spans.
- [[components/dt-lsp/lsp-tests|LSP Tests]] — handler tests on a fixture project and a stdio protocol test.

## Key Files

- `crates/dt-lsp/build.rs` — Embeds `GIT_HASH` at compile time.
- `crates/dt-lsp/src/main.rs` — Tokio LSP stdio loop and `--check <PROJECT>` (`run_check`) / `--version` CLI modes.
- `crates/dt-lsp/src/server.rs` — `DoctrackServer` (`new`, `LanguageServer` handlers including `goto_definition`, `did_open`, `did_save`) and `run_watcher`.
- `crates/dt-lsp/src/capabilities.rs` — `server_capabilities`.
- `crates/dt-lsp/src/hover.rs` — `handle_hover`.
- `crates/dt-lsp/src/definition.rs` — `handle_goto_definition`.
- `crates/dt-lsp/src/diagnostics.rs` — `check_note`.
- `crates/dt-lsp/src/nav.rs` — shared helpers such as `naming`, `ref_at` and `obsidian_link`.
- `crates/dt-lsp/src/lens.rs`, `crates/dt-lsp/src/references.rs`, `crates/dt-lsp/src/links.rs`, `crates/dt-lsp/src/symbols.rs` and `crates/dt-lsp/src/commands.rs` — the phase 2 handlers.
- `crates/dt-lsp/tests/protocol.rs` — the stdio protocol test.

## Dependencies

- **Internal**: [[features/dt-index|dt-index]], [[features/dt-watch|dt-watch]].
- **Used by**: [[features/editor-extensions|editor-extensions]] starts the server in VS Code and Zed.
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]].
- **Interfaces**: [[interfaces/lsp-protocol-surface|LSP Protocol Surface]], [[interfaces/dt-index-api|dt-index API]].
- **External**: `tower-lsp`, `lsp-types`, `arc-swap`, `tokio`.

## API Surface

LSP requests/notifications: `initialize`, `initialized`, `shutdown`, `textDocument/hover`, `textDocument/definition`, `textDocument/references`, `textDocument/codeLens`, `textDocument/documentLink`, `workspace/symbol`, `workspace/executeCommand` (`doctrack.openNotes`, `doctrack.openInObsidian`, `doctrack.notesForFile`), `textDocument/didOpen`, `textDocument/didSave`, and `textDocument/publishDiagnostics`. CLI: `doctrack-lsp --check <PROJECT>`.

## Notes

Shares `.doctrack/.cache/` (`symbols-v1.json`) with [[features/dt-cli|dt-cli]] via `Index::build()` and uses `ArcSwap<Index>` for atomic initialization swaps.
