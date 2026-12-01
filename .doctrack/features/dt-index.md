---
feature: dt-index
type: feature
doctrack_version: "3.0.0"
files:
  - crates/dt-index/src/lib.rs
  - crates/dt-index/src/index.rs
  - crates/dt-index/src/vault.rs
  - crates/dt-index/src/symbols.rs
  - crates/dt-index/src/matching.rs
  - crates/dt-index/tests/index_integration.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/claude
---
# dt-index

## Purpose

`dt-index` is the core bidirectional code↔documentation indexing library. It parses every `.doctrack/` markdown note, extracts code symbols across 8 programming languages via tree-sitter, and links notes to symbols across three graded confidence tiers (`Exact`, `Strong`, `Fuzzy`). It has zero dependency on MCP or LSP so all consumers share one authoritative model.

## Architecture

```mermaid
flowchart TD
    Build[Index Store] --> Lookup[build_file_lookup]
    Build --> Vault[Vault Parser]
    Build --> Symbols[Symbol Extractor]
    Vault --> Match[Doc Matcher]
    Symbols --> Match
    class Build,Vault,Symbols,Match internal-link;
```

## Components

- [[components/dt-index/index-store|Index Store]] — `Index` concurrent maps, `build`, `resolve_file_ref`, and incremental relink/remove methods.
- [[components/dt-index/vault-parser|Vault Parser]] — Frontmatter, registry table, inline backtick path/identifier, and wikilink extraction.
- [[components/dt-index/symbol-extractor|Symbol Extractor]] — Tree-sitter AST queries for Rust, Python, JS, TS, Go, Java, C, and C++.
- [[components/dt-index/doc-matcher|Doc Matcher]] — Three-tier linking (`Exact`, `Strong`, `Fuzzy`) with fan-out caps and nucleo scoring.
- [[components/dt-index/index-integration-tests|Index Integration Tests]] — 17 fixture-based end-to-end tests covering full builds, multi-language extraction, and incremental relinking.

## Key Files

- `crates/dt-index/src/lib.rs` — Crate root re-exporting `Index`.
- `crates/dt-index/src/index.rs` — `Index`, `SymbolId`, `DocLink`, `SymbolRef`, `MatchConfidence`.
- `crates/dt-index/src/vault.rs` — `VaultNote`, `FileRef`, `FileRefSource`, `Frontmatter`.
- `crates/dt-index/src/symbols.rs` — `CodeSymbol`, `SymbolKind`, `extract_symbols`, `SUPPORTED_EXTENSIONS`.
- `crates/dt-index/src/matching.rs` — `link_all`, `link_note`.
- `crates/dt-index/tests/index_integration.rs` — On-disk fixture integration suite.

## Dependencies

- **Internal**: Consumed by [[features/dt-watch|dt-watch]], [[features/dt-mcp|dt-mcp]], and [[features/dt-lsp|dt-lsp]].
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]].
- **Decisions**: [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]], [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]].
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]].
- **External**: `tree-sitter`, `dashmap`, `nucleo-matcher`, `serde_yaml`, `walkdir`, `anyhow`.

## API Surface

`Index::new`, `Index::build`, `Index::reindex_note`, `Index::remove_note`, `Index::reindex_code_file`, `Index::remove_code_file`, `Index::resolve_file_ref`, `Index::resolve_abbreviated_path`, `Index::collect_code_files`, `Index::set_symbols`, `Index::unlink_note`, `Index::relink_notes_for_file`, `Index::docs_for_symbol`, `Index::verified_docs_for_symbol`, `Index::definitions_of`, `Index::symbols_for_note`, `MatchConfidence::is_verified`, and `Display::fmt`.

## Notes

Capped at `DEFAULT_MAX_INDEXED_FILES` (20,000, resolved via `max_indexed_files` from `DOCTRACK_MAX_INDEXED_FILES`), prioritizing vault-referenced files ahead of unreferenced project files. Tier 2 identifiers obey `MIN_IDENT_LEN` and `MAX_STRONG_FANOUT`, while Tier 3 `best_fuzzy_file` requires `FUZZY_SCORE_THRESHOLD`. See [[references/analysis-backlog|Analysis Backlog]] for B1 (`.gitignore`-aware walk) and B2 (`SymbolId` overload discrimination).
