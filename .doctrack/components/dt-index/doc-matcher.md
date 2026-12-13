---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/matching.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
related:
  - "[[components/dt-index/vault-parser|Vault Parser]]"
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[concepts/tiered-confidence-matching|Tiered Confidence Matching]]"
  - "[[concepts/incremental-reindexing|Incremental Reindexing]]"
  - "[[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]"
aliases:
  - "Doc Matcher"
summary: "Links parsed VaultNote records and extracted CodeSymbol definitions into bidirectional sym_to_docs and doc_to_syms maps using three ordered confidence tiers (Exact, Strong, Fuzzy)."
---
# Doc Matcher

## Responsibility

Links parsed `VaultNote` records and extracted `CodeSymbol` definitions into bidirectional `sym_to_docs` and `doc_to_syms` maps using three ordered confidence tiers (`Exact`, `Strong`, `Fuzzy`).

## Internal Logic

`link_all` iterates all notes and calls `link_note`, which deduplicates `(file, name)` links in order so the strongest tier always wins:
1. **Tier 1 (`Exact`)**: Resolves every `file_ref` via `Index::resolve_file_ref` (honoring optional `:line` ranges).
2. **Tier 2 (`Strong`)**: Matches `code_idents` with length >= `MIN_IDENT_LEN` (3) via `Index::definitions_of`, skipping identifiers whose definition count exceeds `MAX_STRONG_FANOUT` (8).
3. **Tier 3 (`Fuzzy`)**: Only when a note has no `Exact` link, `best_fuzzy_file` uses `nucleo_matcher` to select at most one file scoring >= `FUZZY_SCORE_THRESHOLD` (80).

```mermaid
flowchart TD
    Note[VaultNote] --> T1[Tier 1: Exact file_refs]
    T1 --> T2[Tier 2: Strong code_idents]
    T2 --> Check{Has Exact link?}
    Check -->|no| T3[best_fuzzy_file >= 80]
    Check -->|yes| Done[Store doc_to_syms + sym_to_docs]
    T3 --> Done
```

## Key Symbols

- `link_all`, `link_note`, `best_fuzzy_file`.
- Threshold constants: `FUZZY_SCORE_THRESHOLD`, `MAX_STRONG_FANOUT`, `MIN_IDENT_LEN`.

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Reads from**: [[components/dt-index/vault-parser|Vault Parser]], [[components/dt-index/index-store|Index Store]]
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]]
- **Decisions**: [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]
