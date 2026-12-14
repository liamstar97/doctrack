---
type: interface
implementors:
  - dt-lsp
consumers:
  - dt-mcp
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/interface
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Interface: LSP Protocol Surface"
summary: "doctrack-lsp implements the Language Server Protocol over stdio (tower-lsp) so editors inspect and navigate bidirectional code↔doc links and surface note staleness diagnostics."
---
# Interface: LSP Protocol Surface

## Contract

`doctrack-lsp` implements the Language Server Protocol over stdio (`tower-lsp`) so editors inspect and navigate bidirectional code↔doc links and surface note staleness diagnostics.

```mermaid
classDiagram
    class DoctrackServer {
        +initialize(params) InitializeResult
        +hover(params) Hover
        +goto_definition(params) GotoDefinitionResponse
        +references(params) Location[]
        +code_lens(params) CodeLens[]
        +document_link(params) DocumentLink[]
        +symbol(params) SymbolInformation[]
        +execute_command(params) Value
        +did_open(params)
        +did_save(params)
        +publish_diagnostics(uri, diags)
    }
```

## Implementors

- [[features/dt-lsp|dt-lsp]] — Implemented in [[components/dt-lsp/lsp-server|LSP Server]], [[components/dt-lsp/hover-and-definition|Hover and Definition]], [[components/dt-lsp/editor-navigation|Editor Navigation]], and [[components/dt-lsp/vault-diagnostics|Vault Diagnostics]].

## Consumers

- Editor LSP clients (Neovim, VS Code, Zed, Helix) consuming `doctrack-lsp`, plus developers invoking `doctrack-lsp --check <PROJECT>` via [[guides/development|Development Guide]].
- Shares the underlying model with [[features/dt-cli|dt-mcp]] through [[interfaces/dt-index-api|dt-index API]].

## Validation rules

- Workspace and document URIs must be converted via `Url::to_file_path()` (never raw `uri.path()`) so paths containing spaces or percent-encoding resolve accurately.
- `textDocumentSync` uses `TextDocumentSyncKind::NONE` because indexing reads persisted files from disk on open, save, and debounced FS events.
- Diagnostics carry the same severities as `doctrack validate`: `ERROR`, `WARNING` or `HINT`, with the issue kind as the code.
- Commands are `doctrack.openNotes`, which takes a list of note targets, and `doctrack.openInObsidian`, which takes a file URI. Both open documents through `window/showDocument`, so the editor must support it. `doctrack.notesForFile` takes a file URI and returns the note targets without opening anything, for an editor's status bar.
