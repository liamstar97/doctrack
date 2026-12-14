---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/reconcile.rs
  - crates/dt-cli/tests/reconcile.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
  - "[[components/dt-cli/commands|CLI Commands]]"
  - "[[components/dt-cli/reconcile-pass|Reconcile Pass]]"
depends_on:
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
  - "[[components/dt-index/vault-location|Vault Location]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Reconcile"
summary: "Runs `doctrack reconcile plan`, `apply --mechanical` and `signal`: checks notes against the note rules and the code, makes fixes that need no agent, and says when a pass is worth it."
---
# Reconcile

> [!abstract] At a glance
> `crates/dt-cli/src/reconcile.rs` is the quality pass for older vaults. It never starts agent work. It lists findings and batches, makes the mechanical fixes on request, and gives `refresh` one line when a pass is recommended.

## Commands

```text
doctrack reconcile plan [--full] [--paths P...] [--restart]
doctrack reconcile apply --mechanical [--dry-run]
doctrack reconcile signal
```

## Rules

`RULES` lists every note rule with the version that added it, whether doctrack or an agent fixes it, whether an agent needs the code (`code`) or only the note (`shape`), and whether it changes note shape. `rules_version()` is the newest rule's version. Rules added by this unreleased work carry 4.3.0.

## doctrack.toml

`VaultConfig` reads and writes the `[reconcile]` table in the vault's `doctrack.toml`: `rules_version`, `last_pass_date` and `last_pass_commit`. `init` writes it with the current rules. No change log is kept there.

## Findings

`scan` builds the vault index once and collects findings per note from four places:

- `commands::validate` issues: long summaries, bullets and lists, stale file refs, duplicate notes and broken links
- `properties::planned_upgrades`: what `migrate` would change, without writing
- `broken_link_fixes`: broken links whose last part matches exactly one note's file name
- `code_moved`: one `git log` over the vault for each note's last commit, then one `git diff --numstat` per commit. A note counts when its files changed by more than 30% of their lines. A note git doesn't track uses its modified time.

A missing `> [!abstract]` box counts for feature, component, concept, decision, interface and guide notes. Generated notes skip the shape rules.

## Plan

`plan` keeps rules added after `rules_version`, or after the oldest `doctrack_version` when there is no `doctrack.toml`. `--full` keeps every rule. Notes with judgment findings are grouped by their `feature` link, or their folder, in batches of up to 10, worst first. Undocumented files go last, grouped by their first two folders. Each batch has a token estimate: a quarter of its note and code bytes plus 1,500. The plan is written to `reconcile-plan.json` in the vault's cache folder through a temp file, and the plan shows the vault's quality score. Batches already done or in progress in the old plan are kept as they were, so a pass resumes where it stopped. `--restart`, or a plan whose batches are all done, starts a fresh pass. [[components/dt-cli/reconcile-pass|Reconcile Pass]] hands the batches to an agent.

## Apply and signal

`apply_mechanical` runs the vault part of `migrate`, then `rewrite_links`, which keeps anchors, aliases and table escapes and skips fenced code. It reports any note that disappeared.

`signal` recommends a pass when over 20% of notes fail shape checks, over 15% have code that moved on, or a shape rule is new. Days and commits since the last pass are shown only. `signal_line` is what `refresh` prints.

## Tests

`tests/reconcile.rs` seeds real git repos just below and above each threshold, checks plan order, splitting, `--paths`, that a plan keeps started batches, rule scope, that a second `apply` changes nothing, and that `init` writes `doctrack.toml`. The eval's `--reconcile-check` runs the same checks on cue2code, see [[features/vault-regression-eval|Vault Regression Eval]].

## Key symbols

| Symbol | Role |
|---|---|
| `RULES`, `Rule`, `rules_version` | The rule registry |
| `VaultConfig` | `doctrack.toml` |
| `plan`, `Plan`, `Batch`, `format_plan` | `doctrack reconcile plan` |
| `apply_mechanical`, `rewrite_links`, `ApplyReport` | `doctrack reconcile apply --mechanical` |
| `signal` in `crates/dt-cli/src/reconcile.rs`, `Signal`, `signal_line` | `doctrack reconcile signal` and the refresh line |
