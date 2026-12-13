---
type: concept
related_features:
  - "[[features/dt-index]]"
  - "[[features/dt-watch]]"
  - "[[features/dt-cli]]"
  - "[[features/dt-lsp]]"
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Incremental Reindexing"
summary: "Keeps the Index accurate across live edits, renames and deletions without re-parsing unchanged files: dt-watch updates sym_to_docs and doc_to_syms in doctrack-lsp, and the Symbol Cache in .doctrack/.cache/ carries parses across CLI runs."
---
# Incremental Reindexing

## What it is

Long-lived LSP servers and warm CLI invocations keep `Index` accurate across live edits, symbol renames, and deletions without paying a full tree-sitter parse cost on unchanged files. `dt-watch` updates `sym_to_docs` and `doc_to_syms` atomically in `doctrack-lsp`, while `.doctrack/.cache/` (`symbols-v1.json`, [[components/dt-index/symbol-cache|Symbol Cache]]) avoids re-parsing unchanged files across CLI processes.

## Where it appears

```mermaid
graph LR
    C[Incremental Reindexing] --> F1[dt-index]
    C --> F2[dt-watch]
    C --> F3[dt-cli]
    C --> F4[dt-lsp]
    class C,F1,F2,F3,F4 internal-link;
```

- [[features/dt-index|dt-index]] — Implements `unlink_note`, `set_symbols`, `reindex_note`, `remove_note`, `reindex_code_file`, `remove_code_file`, `build_vault_only`, and `SymbolCache`.
- [[features/dt-watch|dt-watch]] — Debounces filesystem changes (500ms) and dispatches note/code updates in [[components/dt-watch/debounced-watcher|Debounced Watcher]].
- [[features/dt-cli|dt-cli]] — Uses `build_vault_only` for instant validation/`mv`/`migrate`, and `SymbolCache` for warm symbol queries.
- [[features/dt-lsp|dt-lsp]] — Reindexes on `did_open`/`did_save` and streams watcher events into `publish_diagnostics`.

## Key decisions

- [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]] — Concurrent map granularity requires releasing `DashMap` shard guards before calling `remove_if` to avoid deadlocks.
- [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]] — Replaces a background MCP daemon with `build_vault_only` + `.doctrack/.cache/`.
