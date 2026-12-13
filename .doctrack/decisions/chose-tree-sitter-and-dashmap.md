---
type: decision
status: accepted
date: "2026-04-09"
related_features:
  - "[[features/dt-index]]"
  - "[[features/dt-watch]]"
  - dt-mcp
  - "[[features/dt-lsp]]"
last_updated: "2026-12-13"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
aliases:
  - "Decision: Chose Tree-sitter and DashMap"
summary: "doctrack-mcp and doctrack-lsp need fast, local, multi-language symbol extraction across 8 languages (Rust, Python, JS, TS, Go, Java, C, C++) plus concurrent read/write access from MCP request..."
---
# Decision: Chose Tree-sitter and DashMap

## Status

**Accepted**

## Context

`doctrack-mcp` and `doctrack-lsp` need fast, local, multi-language symbol extraction across 8 languages (Rust, Python, JS, TS, Go, Java, C, C++) plus concurrent read/write access from MCP request handlers, LSP handlers, and background `dt-watch` threads without running external compiler toolchains.

## Decision

Use in-process `tree-sitter` grammars with S-expression queries in [[components/dt-index/symbol-extractor|Symbol Extractor]], and store all index maps inside `DashMap` shards in [[components/dt-index/index-store|Index Store]].

```mermaid
flowchart LR
    Code[Source Files] -->|in-process AST| TS[tree-sitter Queries]
    TS --> DM[DashMap Concurrent Maps]
    DM --> MCP[dt-mcp]
    DM --> LSP[dt-lsp]
    class LSP internal-link;
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|-------------|
| Delegate parsing to per-language LSPs (rust-analyzer, tsserver, jdtls) | Full type resolution | Heavy startup, external runtime dependencies, impractical for one-shot `--coverage` CLI | Too slow and fragile for zero-config CLI/MCP |
| Regex-based symbol scanning | Zero native C deps | Breaks on nested scopes, comments, and multi-line signatures | Too inaccurate for symbol drift detection |
| Global `RwLock<Index>` instead of `DashMap` | Simpler locking | Coarse contention between background indexing/watching and foreground queries | `DashMap` enables per-shard concurrency |

## Consequences

- Zero external language runtimes needed at runtime; all 8 languages index in milliseconds.
- Tree-sitter queries must be tested at compile/test time (`every_language_query_compiles`), because invalid node/field pairs fail query compilation at runtime.
- Callers mutating multiple `DashMap` entries (like `unlink_note`) must drop `get_mut` guards before calling `remove_if` to avoid shard deadlocks.
- See [[concepts/incremental-reindexing|Incremental Reindexing]] and [[features/dt-index|dt-index]].
