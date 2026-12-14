---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/symbols.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-watch/debounced-watcher|Debounced Watcher]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
related:
  - "[[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]]"
aliases:
  - "Symbol Extractor"
summary: "Extracts typed CodeSymbol definitions (name, SymbolKind, start_line, end_line) from source files across 8 programming languages using tree-sitter S-expression queries."
---
# Symbol Extractor

## Responsibility

Extracts typed `CodeSymbol` definitions (name, `SymbolKind`, `start_line`, `end_line`) from source files across 8 programming languages using tree-sitter S-expression queries.

## Internal Logic

`is_supported` checks `SUPPORTED_EXTENSIONS` (`rs`, `py`, `js`, `jsx`, `ts`, `tsx`, `go`, `java`, `c`, `h`, `cpp`, `cc`, `cxx`, `hpp`). `extract_symbols` selects a grammar and query string via `language_for`, then runs `extract_with_language` and maps captures through `parse_kind` (`Function`, `Class`, `Struct`, `Enum`, `Interface`, `Module`, `Constant`, `Method`). Query compilation errors surface explicitly as doctrack bugs rather than empty symbol lists.

The kind comes from each pattern's `#set! kind` property, so a pattern that captures several node types still reports the right kind. `tsx` files use the TSX grammar, so JSX parses. JavaScript and TypeScript also capture arrow functions assigned to a name and top-level or exported `const` names. When two patterns capture the same name at the same position, the more specific kind wins over `Constant`.

## Positions and parents

Each `CodeSymbol` carries `col`, the UTF-16 column of its name, and `body_start` and `body_end`, its full node rows. `enclosing_type` records the type a method sits in as `parent`; a `Function` with a parent becomes a `Method`. `qualified_name` joins the two with `separator` (`::` in Rust and C++, `.` elsewhere), and `split_qualified` reads `Type::name` or `Type.name` back from a note.

```mermaid
flowchart LR
    Path[Source Path] --> Check[is_supported]
    Check --> Lang[language_for]
    Lang --> Parse[extract_with_language]
    Parse --> Kind[parse_kind]
    Kind --> Out[CodeSymbol list]
```

## Key Symbols

- `CodeSymbol`, `SymbolKind`, `SUPPORTED_EXTENSIONS`, `is_supported`, `extract_symbols`.
- Per-language query builders: `rust_queries`, `python_queries`, `js_queries`, `ts_queries`, `go_queries`, `java_queries`, `c_queries`, `cpp_queries`.
- Internal helpers and regression test: `language_for`, `extract_with_language`, `parse_kind`, `every_language_query_compiles`.
- Positions and parents: `qualified_name`, `body_contains`, `body_range`, `separator`, `language_name`, `split_qualified`, `enclosing_type`.

