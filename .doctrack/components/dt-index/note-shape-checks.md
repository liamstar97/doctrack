---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/shape.rs
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-index/vault-validator|Vault Validator]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
aliases:
  - "Note Shape Checks"
summary: "Finds the bullets and lists in a note body that are too long for a person to skim, for the LONG BULLET and LONG LIST validation warnings."
---
# Note Shape Checks

> [!abstract] At a glance
> `shape::scan` reads a note body and reports bullets over 60 words and lists over 15 items. `validate` turns the first of each into one warning per note, so `--strict` fails until the note is reshaped.

## Rules

| Check | Limit | Fix |
| --- | --- | --- |
| LONG BULLET | 60 words, counting wrapped lines | Split it, or move the detail into a table or a collapsed `> [!info]-` callout. |
| LONG LIST | 15 top-level items | Use a table, or split the list under headings. |

## What it skips

- Fenced code blocks.
- Callouts (`>` lines), because a collapsed callout is where long detail belongs.
- Nested items, which count toward their parent list's length only once.

## Key symbols

| Symbol | Role |
| --- | --- |
| `scan` | One pass over the body; returns `Shape`. |
| `Shape` | Long bullets and long lists, each with its body line number. |
| `BULLET_MAX_WORDS`, `LIST_MAX_ITEMS` | The two limits. |
