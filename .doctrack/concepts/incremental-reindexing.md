---
type: concept
related_features:
  - dt-index
  - dt-watch
  - dt-mcp
  - dt-lsp
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/claude
---
# Incremental Reindexing

## What it is

Long-lived MCP and LSP servers keep `Index` accurate across live edits, symbol renames, and deletions without full rebuilds. Both `sym_to_docs` and `doc_to_syms` are updated atomically by unlinking stale edges before relinking affected notes or retiring deleted symbols from `symbol_names`.

## Where it appears

```mermaid
graph LR
    C[Incremental Reindexing] --> F1[dt-index]
    C --> F2[dt-watch]
    C --> F3[dt-mcp]
    C --> F4[dt-lsp]
    class C,F1,F2,F3,F4 internal-link;
```

- [[features/dt-index|dt-index]] — Implements `unlink_note`, `set_symbols`, `reindex_note`, `remove_note`, `reindex_code_file`, and `remove_code_file` in [[components/dt-index/index-store|Index Store]].
- [[features/dt-watch|dt-watch]] — Debounces filesystem changes (500ms) and dispatches note/code updates in [[components/dt-watch/debounced-watcher|Debounced Watcher]].
- [[features/dt-mcp|dt-mcp]] — Reindexes targeted notes/files on `validate_note`, `docs_for_file`, and `check_impact`.
- [[features/dt-lsp|dt-lsp]] — Reindexes on `did_open`/`did_save` and streams watcher events into `publish_diagnostics`.

## Key decisions

- [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]] — Concurrent map granularity requires releasing `DashMap` shard guards before calling `remove_if` to avoid deadlocks.
