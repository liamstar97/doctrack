---
feature: "[[features/dt-lsp]]"
type: component
files:
  - crates/dt-lsp/src/nav.rs
  - crates/dt-lsp/src/lens.rs
  - crates/dt-lsp/src/references.rs
  - crates/dt-lsp/src/links.rs
  - crates/dt-lsp/src/symbols.rs
  - crates/dt-lsp/src/commands.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-lsp/lsp-server|LSP Server]]"
  - "[[components/dt-lsp/hover-and-definition|Hover and Definition]]"
depends_on:
  - "[[components/dt-index/code-navigation|Code Navigation]]"
  - "[[components/dt-index/index-store|Index Store]]"
implements:
  - "[[interfaces/lsp-protocol-surface|LSP Protocol Surface]]"
aliases:
  - "Editor Navigation"
summary: "Phase 2 editor features in doctrack-lsp: code lens note counts, find references into notes, clickable code refs in notes, workspace search for notes, and commands that open notes in the editor or Obsidian."
---
# Editor Navigation

## Responsibility

Gives editors the phase 2 features of the 4.2 design. A code lens above a documented symbol counts the notes that name it. Find references lists those notes. Code refs in a note become clickable links. Workspace symbol search finds notes by title, alias or file name. Two commands open notes in the editor or in Obsidian.

## Internal Logic

`crates/dt-lsp/src/nav.rs` holds the shared helpers. `mentions` lists the docs for a symbol from `docs_for` with the span in the note that mentions it. `naming` keeps only the notes that name the symbol itself, because a note that lists a whole file in `files:` links every symbol in that file. The lens, references and hover use `naming`; definition from code uses `mentions`. `ref_at` finds the code ref under the cursor in a note and resolves it with `resolve_ref` from [[components/dt-index/code-navigation|Code Navigation]], allowing one column for the backticks. `file_link` builds a file URI with an `#L` line fragment. `obsidian_link` builds an `obsidian://open?path=` URL.

`handle_code_lens` puts one lens on each symbol's name with verified naming notes, titled "1 note" or "N notes", running `doctrack.openNotes` with a list of `NoteTarget` values. `handle_references` works from code or from a ref in a note and can include the declaration. `handle_document_link` links resolved and moved refs. `handle_workspace_symbol` ranks notes by prefix, then substring, then subsequence, up to 200 results.

`crates/dt-lsp/src/commands.rs` turns a command into a `Plan`: show one document, ask the person to pick from several, or explain why there is nothing to open. `DoctrackServer::run_plan` carries the plan out with `window/showMessageRequest` and `window/showDocument`.

## Key Symbols

- `handle_code_lens` in `crates/dt-lsp/src/lens.rs`.
- `handle_references` in `crates/dt-lsp/src/references.rs`.
- `handle_document_link` in `crates/dt-lsp/src/links.rs`.
- `handle_workspace_symbol` in `crates/dt-lsp/src/symbols.rs`.
- `Plan`, `plan_open_notes` and `plan_open_in_obsidian` in `crates/dt-lsp/src/commands.rs`.
- `naming`, `mentions`, `ref_at`, `notes_for_file`, `obsidian_link` and `file_link` in `crates/dt-lsp/src/nav.rs`.
- `OPEN_NOTES` and `OPEN_IN_OBSIDIAN` in `crates/dt-lsp/src/nav.rs` name the two commands.
