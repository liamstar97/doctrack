---
feature: dt-index
type: component
files:
  - crates/dt-index/tests/index_integration.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# Index Integration Tests

## Responsibility

Provides 17 fixture-based end-to-end tests in `crates/dt-index/tests/index_integration.rs` verifying full `Index::build`, file reference resolution, confidence tiering, multi-language symbol extraction, and incremental relink/remove invariants on real temporary directories.

## Internal Logic

Uses a lightweight `Fixture` and RAII `TempDir` helper (avoiding extra dev-dependencies) plus `confidences`, `linked_symbol_names`, and `SESSION_RS` fixtures to assert exact link behavior across edits, renames, deletions, fan-out caps, `.obsidian`/`.trash` exclusions, and undocumented source files.

```mermaid
flowchart LR
    Fx[Fixture + TempDir] --> Write[Write code + vault notes]
    Write --> Build[Index::build]
    Build --> Mutate[Edit / Rename / Delete]
    Mutate --> Reindex[reindex_* / remove_*]
    Reindex --> Assert[Assert sym_to_docs + doc_to_syms]
```

## Key Symbols

- Test harness: `Fixture`, `TempDir`, `confidences`, `linked_symbol_names`, `SESSION_RS`.
- Key regressions guarded: `builds_index_and_links_frontmatter_refs_exactly`, `reindexing_a_note_replaces_its_links`, `renaming_a_symbol_updates_links_in_both_directions`, `fuzzy_links_are_a_labelled_fallback`, `unreferenced_source_files_are_indexed_and_reported_as_undocumented`, `an_ambiguous_identifier_does_not_link_to_everything`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Tests**: [[components/dt-index/index-store|Index Store]], [[components/dt-index/doc-matcher|Doc Matcher]], [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/symbol-extractor|Symbol Extractor]]
- **Concepts**: [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
- **Guides**: [[guides/development|Development Guide]]
