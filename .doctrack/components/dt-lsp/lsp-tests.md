---
feature: "[[features/dt-lsp]]"
type: component
files:
  - crates/dt-lsp/src/test_support.rs
  - crates/dt-lsp/tests/protocol.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
related:
  - "[[components/dt-lsp/editor-navigation|Editor Navigation]]"
  - "[[components/dt-lsp/hover-and-definition|Hover and Definition]]"
  - "[[components/dt-lsp/lsp-server|LSP Server]]"
  - "[[guides/development|Development Guide]]"
aliases:
  - "LSP Tests"
summary: "Tests for doctrack-lsp: handler tests on a small fixture project with known answers, and a protocol test that drives the real binary over stdio like an editor."
---
# LSP Tests

## Responsibility

Tests `doctrack-lsp` at two levels. Handler tests in each module check exact answers on a small fixture project. One protocol test runs the built binary over stdio and checks every phase 2 request end to end.

## Internal Logic

`Fixture` in `crates/dt-lsp/src/test_support.rs` writes a Rust library file with two types that both have `new`, a `helper` function and an `undocumented` function, plus a component note with a Key Symbols section, a concept note that mentions `helper`, and a stale file ref. Each handler test checks its answer against known 0-based lines in those files.

`crates/dt-lsp/tests/protocol.rs` writes the same files, starts `doctrack-lsp` with `CARGO_BIN_EXE_doctrack-lsp`, and speaks framed JSON-RPC. It checks the advertised capabilities, then hover, definition, references, code lens, document links, workspace symbols and `doctrack.openNotes`. The test client answers the server's `window/showMessageRequest` with the first note and `window/showDocument` with success. It then sends `shutdown` and `exit`, closes the pipe and requires the process to end.

## Key Symbols

- `Fixture` in `crates/dt-lsp/src/test_support.rs`.
- `an_editor_session_reaches_every_phase_2_feature` in `crates/dt-lsp/tests/protocol.rs`.
