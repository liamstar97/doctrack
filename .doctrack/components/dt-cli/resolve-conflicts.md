---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/resolve.rs
  - crates/dt-cli/tests/resolve_conflicts.rs
  - crates/dt-cli/tests/common/mod.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
  - "[[components/dt-cli/commands|CLI Commands]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[components/dt-index/conflict-blocks|Conflict Blocks and Ledger]]"
  - "[[components/dt-cli/merge-driver|Semantic Vault Merge Driver]]"
aliases:
  - "Resolve Conflicts"
summary: "Runs the merge conflict queue: lists open conflict blocks, applies a side or merged text only when no fact is lost, defers or flags entries, settles what the code decides, and escalates stale ones."
---
# Resolve Conflicts

> [!abstract] At a glance
> `resolve.rs` handles `doctrack resolve --list`, `--apply`, `--defer`, `--flag`, `--auto` and `--check`. It pairs each conflict block in the vault with its ledger entry, refuses any resolution that drops a fact unless the fact is named with a reason, and deletes the ledger entry once the conflict is settled. `validate` and `refresh` read the same queue.

## Commands

```text
doctrack resolve --list [--json]
doctrack resolve --apply ID (--take ours|theirs | --text FILE|-) [--drop FACT]... [--reason R]
doctrack resolve --defer ID --note TEXT
doctrack resolve --flag ID --reason TEXT
doctrack resolve --auto
doctrack resolve --check BASE OURS THEIRS RESULT [--drop FACT]...
```

`doctrack resolve <SYMBOL>` without a leading `--` still looks up a symbol.

## Loading the queue

`load` builds a vault-only index and matches ledger entries to blocks by ID. A block with no entry gets a rebuilt one (rule `rebuilt`). An entry whose block is gone was settled by hand, and `--list` deletes it. An entry for a generated note has no block and stays in the queue. When a note moved, the entry follows the block's new path. `tree_conflicts` adds vault notes that git left unmerged, from `git ls-files -u`.

## List output

`list` returns `QueueReport` (schema 1). Each `QueueItem` has the block's `path:line` range, the base, ours and theirs text, age in days, attempts, deferrals, `needs_decision`, and `code` locations. Code locations come from code spans in each side: a path gives the whole file, a symbol gives its definition line. With no spans the note's `files:` are used. `format_queue` prints the same as `path:line` links.

## Apply

`apply` runs `missing_facts` on the chosen result. If a fact either side added is missing and not passed with `--drop`, it refuses, adds one attempt and exits 1. `--drop` needs `--reason`. On success `write_choice` writes by part kind: the whole file for `note`, the YAML key for `field:K` (status goes through the merge driver's `set_status`), the matching row for `row`, and the block's place for sections and the preamble. An empty section result removes the empty heading too. The ledger file is then deleted, and the `doctrack/status/conflicted` tag comes off once no flagged entry for that note is left.

## Defer, flag and escalation

`defer` adds a dated note and one attempt. `flag` sets status `flagged` with a reason and adds the `doctrack/status/conflicted` tag beside the note's real status tag. `needs_decision` is true once an entry is 14 days old (`ESCALATE_DAYS`) or has 3 attempts (`ESCALATE_ATTEMPTS`). Attempts count refused applies and defers. `now()` reads `DOCTRACK_NOW` so tests can move the clock.

## Settling from code

`auto_clear` looks at section, row and preamble blocks. Only spans that look like code count (a path, `::`, `.`, `()`, `_` or an inner capital). A side wins when every reference only it makes exists in the code and none of the other side's own references do. The win goes through `apply` with the losing side's facts as drops. `refresh` calls `refresh_conflicts`, which runs this, counts open conflicts and lists the ones that need a decision. This means `refresh` can now write notes.

## Validate

`ledger_warnings` gives `validate` an `OpenConflict` warning for a ledger-only entry and a `NeedsDecision` warning for an escalated one.

## Key symbols

| Symbol | Role |
| --- | --- |
| `list`, `format_queue`, `QueueReport`, `QueueItem`, `QueueSide`, `CodeRef`, `Location` | The queue. |
| `apply`, `format_apply`, `ApplyOptions`, `ApplyReport`, `Choice` | Apply a resolution. |
| `defer`, `flag`, `format_update`, `UpdateReport` | Keep an entry open. |
| `auto_clear`, `auto`, `format_auto`, `AutoReport`, `AutoCleared` | Settle from code. |
| `ledger_warnings`, `LedgerWarning`, `refresh_conflicts`, `DecisionNeeded` | Feed validate and refresh. |
| `now`, `age_days`, `needs_decision`, `ESCALATE_DAYS`, `ESCALATE_ATTEMPTS`, `CONFLICTED_TAG`, `QUEUE_SCHEMA` | Clock and escalation. |

## Tests

`tests/resolve_conflicts.rs` builds real git repos through `tests/common/mod.rs` and covers the list shape, rebuilt and settled entries, unmerged notes, refused applies, writes per part kind, defers, escalation at day 14 and 3 attempts, settling from code and symbol lookup still working.

## Checking a resolution done another way

`check_facts` runs the coverage check on four texts, with `-` meaning no base, and `format_check` prints what the result lost. `--check` exits 1 when a fact is missing. The resolve skill uses it to check a merge written by hand, and the agent eval scores every case with it.
