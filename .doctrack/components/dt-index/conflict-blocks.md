---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/conflict.rs
  - crates/dt-index/src/facts.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/merge-driver|Semantic Vault Merge Driver]]"
  - "[[components/dt-index/vault-validator|Vault Validator]]"
  - "[[components/dt-index/vault-parser|Vault Parser]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
aliases:
  - "Conflict Blocks and Ledger"
summary: "Writes and reads the conflict blocks the merge driver leaves in a note when both sides changed the same part, keeps the matching ledger entries in .doctrack/.conflicts/, and lists a note's facts so a merge can prove it dropped none."
---
# Conflict Blocks and Ledger

> [!abstract] At a glance
> When both sides of a merge changed the same part of a note, the merge driver keeps both versions in a conflict block instead of writing git markers. `conflict.rs` renders and parses those blocks and stores one JSON ledger entry per conflict. `facts.rs` lists the facts in a note so the driver can check that the merged note still holds every fact either side added.

## Conflict block format

```text
<!-- doctrack:conflict id=c1a2b3c4 part="section:Details" -->
> [!warning] Merge conflict in section "Details"
> **Ours: main @ 1a2b3c4**
> > text from our side
> **Theirs: feature @ 5d6e7f8**
> > text from their side
<!-- /doctrack:conflict id=c1a2b3c4 -->
```

A side that removed the part shows `_(removed on this side)_`. Blocks inside fenced code are examples and are not parsed. The ID is `c` plus 8 hex digits of a SHA-256 over the note path, the part and both sides, so the same conflict always gets the same ID.

## Ledger

Each conflict also gets `.doctrack/.conflicts/<id>.json` (`LedgerEntry`, schema 1): note path, part, the rule that kept it, creation time, the base, ours and theirs sides with branch label and commit, status `open`, attempt count, deferrals and a reason. The vault parser skips `.conflicts/`. `read_ledger` keeps a parse error per bad file instead of failing.

## Facts

`note_facts` returns a set of strings such as `tags:doctrack/type/feature`, `heading:Details`, `row:`, `bullet:`, `link:` and `code:`. Facts inside both sides of a conflict block count. A field block's side is read as YAML: list items count as `key:item`, and `status: X` counts as the tag `doctrack/status/X`, because that is where a settled status lives. `missing_facts` reports each fact that ours or theirs added and the result lacks. A fact that one side deleted from the base is not required, and the caller can list facts it removed on purpose, such as a losing status tag.

## Key symbols

| Symbol | Role |
| --- | --- |
| `render_conflict_block`, `parse_conflict_blocks`, `ConflictBlock` | Write and read blocks. |
| `conflict_id`, `part_title` | Stable IDs and the human part name. |
| `LedgerEntry`, `ConflictSide`, `Deferral`, `LEDGER_SCHEMA`, `LEDGER_DIR` | Ledger data. |
| `ledger_dir`, `write_ledger_entry`, `read_ledger` | Ledger files. |
| `note_facts`, `missing_facts`, `normalize_row` | Coverage check. |
