---
feature: dt-index
type: feature
doctrack_version: "4.1.0"
files:
  - crates/dt-index/src/lib.rs
  - crates/dt-index/src/index.rs
  - crates/dt-index/src/cache.rs
  - crates/dt-index/src/validate.rs
  - crates/dt-index/src/vault.rs
  - crates/dt-index/src/symbols.rs
  - crates/dt-index/src/matching.rs
  - crates/dt-index/src/shape.rs
  - crates/dt-index/src/refs.rs
  - crates/dt-index/src/nav.rs
  - crates/dt-index/src/conflict.rs
  - crates/dt-index/src/facts.rs
  - crates/dt-index/tests/index_integration.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "dt-index is the core bidirectional code↔documentation indexing library."
---
# dt-index

## Purpose

`dt-index` is the core bidirectional code↔documentation indexing library. It parses `.doctrack/` markdown notes, extracts code symbols across 8 programming languages via tree-sitter (cached in `.doctrack/.cache/` `symbols-v1.json`), links notes to symbols across three graded confidence tiers (`Exact`, `Strong`, `Fuzzy`), resolves Obsidian wikilinks accurately, and validates vault schema hygiene.

## Architecture

```mermaid
flowchart TD
    Build[Index Store] --> Lookup[build_file_lookup]
    Build --> Vault[Vault Parser]
    Build --> Cache[Symbol Cache]
    Cache -->|miss| Symbols[Symbol Extractor]
    Vault --> Match[Doc Matcher]
    Symbols --> Match
    Build --> Val[Vault Validator]
    class Build,Vault,Cache,Symbols,Match,Val internal-link;
```

## Components

- [[components/dt-index/index-store|Index Store]] — `Index` concurrent maps, `build`, `build_vault_only`, `resolve_file_ref`, `resolve_wikilink`, `backlinks_for_note`, and incremental relink/remove methods.
- [[components/dt-index/symbol-cache|Symbol Cache]] — Atomic mtime/size tree-sitter cache at `.doctrack/.cache/` (`symbols-v1.json`).
- [[components/dt-index/vault-validator|Vault Validator]] — Shared validation (`validate_note`, `validate_vault`) for refs, wikilinks, tags, and Mermaid hygiene.
- [[components/dt-index/vault-parser|Vault Parser]] — Frontmatter, registry table, inline backtick path/identifier, and `normalize_wikilink_target` extraction.
- [[components/dt-index/symbol-extractor|Symbol Extractor]] — Tree-sitter AST queries for Rust, Python, JS, TS, Go, Java, C, and C++.
- [[components/dt-index/doc-matcher|Doc Matcher]] — Three-tier linking (`Exact`, `Strong`, `Fuzzy`) with fan-out caps and nucleo scoring.
- [[components/dt-index/note-shape-checks|Note Shape Checks]] — `shape::scan` for the LONG BULLET and LONG LIST warnings.
- [[components/dt-index/code-navigation|Code Navigation]] — positions and targets of every code reference, written to `nav-v1.json` for editors.
- [[components/dt-index/vault-location|Vault Location]] — Where a project's vault is: `DOCTRACK_VAULT`, the personal vault mapping, or `.doctrack/`.
- [[components/dt-index/conflict-blocks|Conflict Blocks and Ledger]] — Conflict blocks, the `.conflicts/` ledger, and the merge coverage check.
- [[components/dt-index/index-integration-tests|Index Integration Tests]] — 22 fixture-based end-to-end tests covering full builds, `build_vault_only`, wikilinks, cache invalidation/flush/clear, validation, and incremental relinking.

## Key Files

- `crates/dt-index/src/lib.rs` — Crate root re-exporting `Index` and submodules `cache`, `validate`, `index`, `matching`, `symbols`, `vault`.
- `crates/dt-index/src/index.rs` — `Index` (incl. `flush_symbol_cache`), `SymbolId`, `DocLink`, `SymbolRef`, `MatchConfidence`, `WikilinkResolution`.
- `crates/dt-index/src/cache.rs` — `SymbolCache` (`Default::default`, `load`, `get`, `save`, `inspect`, `clear`), `CacheStatus`, `CacheClearResult`, `cache_dir`, `cache_file_path`, `CachedFile`, `CACHE_SCHEMA_VERSION`, `CACHE_DIR_NAME`, `CACHE_FILE_NAME`, `file_stamp`.
- `crates/dt-index/src/validate.rs` — `IssueSeverity`, `IssueKind`, `ValidationIssue`, `NoteValidation` (`has_errors`, `has_issues`), `validate_note`, `validate_vault`, `check_tags`, `check_mermaid`, `contains_hex_color`.
- `crates/dt-index/src/vault.rs` — `VaultNote`, `FileRef`, `FileRefSource`, `Frontmatter`, `normalize_wikilink_target`.
- `crates/dt-index/src/symbols.rs` — `CodeSymbol`, `SymbolKind`, `extract_symbols`, `SUPPORTED_EXTENSIONS`.
- `crates/dt-index/src/matching.rs` — `link_all`, `link_note`.
- `crates/dt-index/src/shape.rs` — `scan`, `Shape`, `BULLET_MAX_WORDS`, `LIST_MAX_ITEMS`.
- `crates/dt-index/src/refs.rs` — `NoteRef`, `Span`, `RefTarget`.
- `crates/dt-index/src/nav.rs` — `NavCache`, `resolve_ref`, `summarize`.
- `crates/dt-index/src/conflict.rs` — `render_conflict_block`, `parse_conflict_blocks`, `LedgerEntry`, `write_ledger_entry`, `read_ledger`.
- `crates/dt-index/src/facts.rs` — `note_facts`, `missing_facts`.
- `crates/dt-index/tests/index_integration.rs` — On-disk fixture integration suite.

## Dependencies

- **Internal**: Consumed by [[features/dt-watch|dt-watch]], [[features/dt-cli|dt-cli]], and [[features/dt-lsp|dt-lsp]].
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]].
- **Decisions**: [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]], [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]].
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]].
- **External**: `tree-sitter`, `dashmap`, `nucleo-matcher`, `serde_yaml`, `serde_json`, `walkdir`, `anyhow`.

## API Surface

`Index::new`, `Index::build`, `Index::build_vault_only`, `Index::reindex_note`, `Index::remove_note`, `Index::reindex_code_file`, `Index::remove_code_file`, `Index::flush_symbol_cache`, `Index::resolve_file_ref`, `Index::resolve_abbreviated_path`, `Index::resolve_wikilink`, `Index::backlinks_for_note`, `Index::collect_code_files`, `Index::set_symbols`, `Index::unlink_note`, `Index::relink_notes_for_file`, `Index::docs_for_symbol`, `Index::verified_docs_for_symbol`, `Index::definitions_of`, `Index::symbols_for_note`, `MatchConfidence::is_verified`, `Display::fmt`.

## Notes

Capped at `DEFAULT_MAX_INDEXED_FILES` (20,000, resolved via `max_indexed_files` from `DOCTRACK_MAX_INDEXED_FILES`), prioritizing vault-referenced files ahead of unreferenced project files. Tier 2 identifiers obey `MIN_IDENT_LEN` and `MAX_STRONG_FANOUT`, while Tier 3 `best_fuzzy_file` requires `FUZZY_SCORE_THRESHOLD`. See [[references/analysis-backlog|Analysis Backlog]] for B1 (`.gitignore`-aware walk) and B2 (`SymbolId` overload discrimination).
