---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/validate.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/commands|CLI Commands]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
  - "[[components/dt-index/index-store|Index Store]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[concepts/knowledge-graph-schema|Knowledge Graph Schema]]"
aliases:
  - "Vault Validator"
summary: "Provides shared, machine-readable vault note validation (validate_note and validate_vault) covering stale/ambiguous file references, line-bound checks, Obsidian-accurate wikilinks, doctrack/ tag taxonomy, and Mermaid diagram hygiene."
---
# Vault Validator

## Responsibility

Provides shared, machine-readable vault note validation (`validate_note` and `validate_vault`) covering stale/ambiguous file references, line-bound checks, Obsidian-accurate wikilinks, `doctrack/` tag taxonomy, and Mermaid diagram hygiene.

## Internal Logic

`validate_note` inspects a `VaultNote` against `Index`: file refs resolve via `resolve_file_ref`, wikilinks via `resolve_wikilink`, tags via `check_tags` (accepting `doctrack/audience/agent`, `human` and legacy `claude`, and flagging missing categories, stray non-`doctrack/` tags and the retired `doctrack/audience/machine`), and fenced Mermaid blocks via `check_mermaid` + `contains_hex_color` (flagging `[[wikilinks]]` and `#hex` colors).

```mermaid
flowchart TD
    Note[VaultNote] --> Refs[resolve_file_ref]
    Note --> Links[resolve_wikilink]
    Note --> Tags[check_tags]
    Note --> Mermaid[check_mermaid + contains_hex_color]
    Refs --> Out[NoteValidation]
    Links --> Out
    Tags --> Out
    Mermaid --> Out
```

## Key Symbols

- `IssueSeverity` (`Error`, `Warning`, `Hint`; a hint never fails a run and shows only with `--strict`), `IssueKind`, `ValidationIssue`, `NoteValidation` (`has_errors`, `has_issues`).
- Functions: `validate_note`, `validate_vault`, `check_tags`, `check_mermaid`, `contains_hex_color`, `check_mermaid_links`, `mermaid_blocks`, `mermaid_link_targets`, `mermaid_node_labels`, `is_id_char`, `check_aliases`, `check_summary`, `check_table_links` (an unescaped `|` inside a table-row wikilink splits the cell), `check_generated` (a `generated: true` note whose body no longer matches `generated_hash`; such notes skip `check_summary`).
- Schema 4.1 kinds: `MermaidDeadLink` warns when a node with the `internal-link` class has a label (or, without a label, an ID) that resolves to no note. `AliasCollision` warns when an `aliases` entry matches another note's alias, title or file stem. Broken and ambiguous wikilinks that come from frontmatter name their property in the message.
- Registry check: `MissingRegistryNote` warns when a File Registry table (a table with a file column and a Feature or Component column) names a feature or component that has no note. `registry_names` reads those tables and `missing_registry_names` returns each missing name with its row count, which `coverage` sums into `registry_rows_without_note`.
- Conflict markers: `check_conflict_markers` raises one `ConflictMarker` error per note that still holds git conflict markers, read from `VaultNote::conflict_markers`. Markers inside fenced code are examples and don't count.
- Open conflicts: `OpenConflict` warns once per doctrack conflict block, with its ID, part and line, and points to `doctrack resolve --list`. See [[components/dt-index/conflict-blocks|Conflict Blocks and Ledger]].
- Files named only inside a conflict: a file reference that appears only in a conflict block's sides counts as unchecked, not stale. One side may name a file the other side deleted, and the merge commit must not be blocked by that. The reference is checked again once the conflict is settled.
- Escalated conflicts: `NeedsDecision` warns when a conflict is 14 days old or has 3 attempts. The CLI adds it from the ledger, see [[components/dt-cli/resolve-conflicts|Resolve Conflicts]].
- Duplicate notes: `DuplicateNote` warns when another note of the same type lists exactly the same two or more files, which happens when two branches each add a note for the same code.
- Symbol pairs: `check_symbol_refs` warns `PairedNameMissing` when a `` `name` in `path` `` pair names a symbol the path does not define, and `PairedNameMoved` when exactly one other file defines it, naming that file. `KeySymbolAmbiguous` is a hint for a bare Key Symbols name with several definitions.
- `check_symbol_refs` skips notes in a superseded state and vaults with no parsed code. `ValidationIssue::range` gives the reference's position, which `file_ref_range` also fills for file-reference issues.
- Summary check: `LongSummary` warns when the `summary` property runs past `SUMMARY_MAX_WORDS` (40) words. The migrate drafter never cuts a summary, so a long one is flagged for rewriting instead.

