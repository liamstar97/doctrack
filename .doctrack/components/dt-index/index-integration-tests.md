---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/tests/index_integration.rs
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
related:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-index/doc-matcher|Doc Matcher]]"
  - "[[components/dt-index/vault-parser|Vault Parser]]"
  - "[[components/dt-index/symbol-extractor|Symbol Extractor]]"
  - "[[components/dt-index/symbol-cache|Symbol Cache]]"
  - "[[components/dt-index/vault-validator|Vault Validator]]"
  - "[[concepts/incremental-reindexing|Incremental Reindexing]]"
  - "[[concepts/tiered-confidence-matching|Tiered Confidence Matching]]"
  - "[[guides/development|Development Guide]]"
aliases:
  - "Index Integration Tests"
summary: "Provides 21 fixture-based end-to-end tests in crates/dt-index/tests/index_integration.rs verifying full and vault-only Index::build, file reference resolution, Obsidian wikilink resolution, symbol..."
---
# Index Integration Tests

## Responsibility

Provides 21 fixture-based end-to-end tests in `crates/dt-index/tests/index_integration.rs` verifying full and vault-only `Index::build`, file reference resolution, Obsidian wikilink resolution, symbol caching, schema validation, confidence tiering, multi-language symbol extraction, and incremental relink/remove invariants.

## Internal Logic

Uses a lightweight `Fixture` and RAII `TempDir` helper plus `confidences`, `linked_symbol_names`, and `SESSION_RS` fixtures to assert exact link behavior across edits, renames, deletions, `#heading`/`#^block`/stem wikilinks, `.cache/` hits and corruption recovery, and tag/Mermaid validation.

```mermaid
flowchart LR
    Fx[Fixture + TempDir] --> Write[Write code + vault notes]
    Write --> Build[Index::build / build_vault_only]
    Build --> Mutate[Edit / Rename / Corrupt Cache]
    Mutate --> Reindex[reindex_* / validate_note]
    Reindex --> Assert[Assert links, cache, issues]
```

## Key Symbols

- Test harness: `Fixture`, `TempDir`, `confidences`, `linked_symbol_names`, `SESSION_RS`.
- Key regressions guarded: `builds_index_and_links_frontmatter_refs_exactly`, `resolves_wikilinks_with_anchors_stems_titles_and_detects_ambiguity`, `symbol_cache_persists_hits_invalidates_and_recovers_from_corruption`, `build_vault_only_skips_symbol_extraction`, `validate_note_checks_refs_wikilinks_tags_and_mermaid`, `reindexing_a_note_replaces_its_links`, `renaming_a_symbol_updates_links_in_both_directions`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Tests**: [[components/dt-index/index-store|Index Store]], [[components/dt-index/doc-matcher|Doc Matcher]], [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]], [[components/dt-index/symbol-cache|Symbol Cache]], [[components/dt-index/vault-validator|Vault Validator]]
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
- **Guides**: [[guides/development|Development Guide]]
