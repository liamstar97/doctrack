---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/merge_driver.rs
  - .doctrack/.gitattributes
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[components/dt-cli/resolve-conflicts|Resolve Conflicts]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
  - "[[components/dt-index/conflict-blocks|Conflict Blocks and Ledger]]"
aliases:
  - "Semantic Vault Merge Driver"
summary: "Merges .doctrack/ notes for git by field, section and table row, and keeps both versions in a conflict block plus a ledger entry when both sides changed the same part, so vault merges never write git markers."
---
# Semantic Vault Merge Driver

> [!abstract] At a glance
> `doctrack merge-driver %O %A %B %P` runs for every `.doctrack/*.md` file git merges. It settles what it can, keeps both versions in a conflict block where both sides changed the same part, writes a ledger entry for each block, and always exits 0 so git never writes `<<<<<<<` markers into a note.

## Rules

| What changed | Result |
| --- | --- |
| `doctrack_version` | Newer semver wins. |
| `last_updated` | Newer date wins. |
| `files`, `tags` and other list fields | Union with deletions applied. `doctrack/audience/claude` becomes `agent`. |
| One side only | That side wins, for a field or a whole section. |
| Both sides added lines to one section | All lines kept, ours first. |
| Both changed different table rows or bullets | Merged by row key: the first cell, or the first code span or wikilink of a bullet. |
| Both changed the same row | Ours kept, plus a row conflict block at the end of the section. |
| Both rewrote the same prose or field | Ours kept, plus a conflict block. |
| `status` on both sides | The code's state when every file is gone, else the more cautious status, else ours plus a block. |
| `generated: true` note | Ours kept and a ledger entry asks for a rebuild, with no block. |
| Malformed frontmatter | Clean line merge if possible, else ours plus a whole-note block. |

Before it writes, the driver checks with `missing_facts` that every fact either side added is still in the result. If one is missing, it keeps ours and adds a whole-note block with both versions.

## Flow

```mermaid
flowchart TD
    In[Base / Ours / Theirs] --> FM[Frontmatter fields]
    FM --> Status[settle_status]
    Status --> Gen{generated?}
    Gen -->|yes| GenBody[merge_generated_body]
    Gen -->|no| Body[merge_body by section]
    Body --> Sec[merge_section: lines, rows, or block]
    Sec --> Check[missing_facts coverage check]
    GenBody --> Write
    Check --> Write[Write note + ledger entries]
```

`set_status` leaves the `doctrack/status/conflicted` tag alone, since that tag marks a flagged conflict and is not a status. `doctrack resolve` reuses `set_status`, `split_frontmatter`, `parse_yaml_mapping` and `format_frontmatter_yaml`.

## Git limits

Git does not run the driver for modify/delete or rename/rename. Those merges stop as tree conflicts with no markers in any note. The driver cannot stage files during a merge, so the pre-commit hook stages `.doctrack/.conflicts/` on the next commit. `GitOracle` checks whether a note's files exist in base, ours and theirs, which the status rule uses.

## Key symbols

| Symbol | Role |
| --- | --- |
| `run_merge_driver` | Reads the three files, labels the sides from git, writes the note and ledger, prints a summary. |
| `merge_note`, `NoteMerge`, `NoteConflict`, `MergeContext`, `SideInfo` | The pure merge, testable without git. |
| `CodeOracle`, `GitOracle`, `NoOracle` | Whether a file exists after the merge. |
| `merge_frontmatter_mappings`, `settle_status`, `set_status` | Field rules. |
| `split_sections`, `merge_body`, `merge_section`, `merge_keyed`, `row_key` | Section and row merges. |
| `merge_generated_body`, `merge_unparsed` | Generated and malformed notes. |
| `diff3`, `lcs_pairs` | Line and token three-way merge. |
| `Conflicts` | Collects blocks and ledger-only conflicts, deduped by ID. |

Fixture tests in `crates/dt-cli/tests/merge_fixtures.rs` run one real `git merge` per design rule.
