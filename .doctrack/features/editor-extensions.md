---
feature: editor-extensions
type: feature
doctrack_version: "4.2.0"
files:
  - editors/vscode/src/extension.ts
  - editors/vscode/src/test/fixture.ts
  - editors/vscode/src/test/runTests.ts
  - editors/vscode/src/test/suite/index.ts
  - editors/vscode/src/test/suite/extension.test.ts
  - editors/vscode/package.json
  - editors/zed/src/lib.rs
  - editors/zed/extension.toml
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "A VS Code extension and a Zed extension that start doctrack-lsp for the languages doctrack indexes and for notes. VS Code also gets a status bar note count and the Obsidian command. Neither is published yet."
---
# editor-extensions

## Purpose

`editors/vscode` and `editors/zed` package `doctrack-lsp` for the two editors 4.2 supports. Every feature comes from [[features/dt-lsp|dt-lsp]]; the extensions find the binary, start it for the right files and add a little editor glue. The VS Code extension also covers Cursor, Antigravity and Windsurf. Neither extension is published, because the design leaves the publisher accounts open.

## Architecture

```mermaid
flowchart TD
    VS[VS Code extension] -->|vscode-languageclient| LSP[dt-lsp]
    Zed[Zed extension] -->|language_server_command| LSP
    VS --> Status[Status bar note count]
    VS --> Obs[Open in Obsidian]
    class LSP internal-link;
```

## Key Files

- `editors/vscode/src/extension.ts` — `activate` starts a `LanguageClient` for `CODE_LANGUAGES` and Markdown under `.doctrack/`. `serverPath` picks the binary from `doctrack.server.path`, then `PATH`, then `~/.local/bin`. Middleware passes the open file to `doctrack.openInObsidian` and sends external links through `DoctrackApi.openExternal`. The status bar calls the server's `doctrack.notesForFile` command.
- `editors/vscode/src/test/runTests.ts` — Downloads a test copy of VS Code with `@vscode/test-electron` and opens the project from `writeFixture` in `editors/vscode/src/test/fixture.ts`, the same files as the dt-lsp protocol test.
- `editors/vscode/src/test/suite/extension.test.ts` — Checks hover, definition from a note, the code lens, the note count and the Obsidian command inside VS Code.
- `editors/vscode/package.json` — The extension manifest with its commands and the `doctrack.server.path` setting.
- `editors/zed/src/lib.rs` — `Doctrack` implements `language_server_command`. `pick_binary` takes `lsp.doctrack-lsp.binary.path` from Zed settings, then `which`, then `~/.local/bin`.
- `editors/zed/extension.toml` — Registers `doctrack-lsp` for Rust, Python, JavaScript, TSX, TypeScript, Go, Java, C, C++ and Markdown.

## Dependencies

- **Internal**: [[features/dt-lsp|dt-lsp]] and its [[interfaces/lsp-protocol-surface|LSP Protocol Surface]].
- **External**: `vscode-languageclient`, `@vscode/test-electron`, `mocha` and `@vscode/vsce` for VS Code; `zed_extension_api` built for `wasm32-wasip1` for Zed.

## API Surface

VS Code commands: **doctrack: Open in Obsidian**, **doctrack: Show notes for this file** and **doctrack: Restart language server**, plus the server's own `doctrack.openNotes`. Setting: `doctrack.server.path`. Zed setting: `lsp.doctrack-lsp.binary.path`.

## Notes

CI runs the VS Code tests under `xvfb-run`, packages a `.vsix` without publishing it, and lints, tests and builds the Zed extension for WebAssembly. Zed has no test runner for extensions, so `editors/zed/README.md` holds a release checklist to run by hand. Zed has no `window/showDocument` support, so its code lens and Obsidian commands can't open anything.
