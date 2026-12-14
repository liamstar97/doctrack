---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/reconcile_pass.rs
  - crates/dt-cli/tests/reconcile_pass.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
depends_on:
  - "[[components/dt-cli/reconcile|Reconcile]]"
  - "[[components/dt-index/vault-location|Vault Location]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Reconcile Pass"
summary: "Runs the agent side of a reconcile pass: `next` hands out one batch, `done` checks it lost no fact and left no finding open, and `score`, `report` and `facts` measure the pass."
---
# Reconcile Pass

> [!abstract] At a glance
> `crates/dt-cli/src/reconcile_pass.rs` turns a plan from [[components/dt-cli/reconcile|Reconcile]] into work an agent does one batch at a time. doctrack does the mechanical part of each batch and checks the agent's result before the batch counts as done.

## Commands

```text
doctrack reconcile next [--yes]
doctrack reconcile done <BATCH> [--removed FACT REASON]... [--allow-findings]
doctrack reconcile score
doctrack reconcile report
doctrack reconcile facts --before <DIR>
```

## Next

`next` plans again with the saved plan's options, so findings reflect files changed since. It resumes a batch already handed out. With nothing started it returns `confirm` and exits 3 until it gets `--yes`; the CLI asks on a terminal. Once every batch is done it returns `finished` and never starts a new pass: only a new `doctrack reconcile plan` does.

Before a batch goes out, `prepare` makes the mechanical changes:

- `drop_deleted_files` takes paths to deleted files out of `files:` and records the commit that deleted each one.
- `draft_glance` writes an At a glance box under the title from the summary and the feature link. A missing summary, or one over 40 words, gets `TODO(doctrack)` instead.
- The batch's notes are copied to the cache, and a hash of every note goes in `prep.json`, so `done` can tell which notes changed or are new.

The handout lists each note's judgment findings with the rule text from `guidance`, a `git diff` of each `code-moved` file since the note's last commit (cut at 400 lines), the files a code batch should read, and the files a new-notes batch needs notes for.

## Done

`done` refuses the batch while any of these hold:

- A fact the batch's notes held is in no note now and `--removed` gives no reason for it.
- A changed or new note holds `TODO(doctrack)`, or validate finds an error in it.
- A judgment finding is still open, unless `--allow-findings` is given. `code-moved` is left out, because only the agent can tell when a note has caught up with its code.
- A new-notes batch has files that still have no note.

Facts are frontmatter list items, table rows, wikilinks and code spans from `dt_index::facts`. Bullets and headings are left out, because shape work rewrites them. A code span that names a missing path is left out too, so pointing a stale reference at the right file needs no reason.

When it passes, the batch is marked done and written to `reconcile-log.json` with the notes and rules, new notes, drafted boxes, dropped references, removed facts with reasons, and the score before and after. After the last batch of an unscoped pass it writes `rules_version`, `last_pass_date` and `last_pass_commit` to `doctrack.toml`.

## Score, report and facts

`quality` scores the vault out of 100: 60% the average share of notes that pass each scored rule, 20% notes with no broken link, and 20% file coverage. `report` turns the log into the PR description. `facts` compares a saved copy of the vault with the vault now.

## Tests

`tests/reconcile_pass.rs` plays the agent against seeded git repos: the confirm step, a full pass with the log and `doctrack.toml`, lost facts with and without a reason, facts that move, placeholders and open findings, diffs and deleted files, new notes, a repointed stale reference, and a finished pass that stays finished. The seeded vault eval runs a scripted agent through a pass on cue2code, see [[features/vault-regression-eval|Vault Regression Eval]].

## Key symbols

| Symbol | Role |
|---|---|
| `next` in `crates/dt-cli/src/reconcile_pass.rs`, `Handout`, `NoteHandout`, `prepare`, `format_handout` | `doctrack reconcile next` |
| `done` in `crates/dt-cli/src/reconcile_pass.rs`, `DoneReport`, `DoneOptions`, `format_done` | `doctrack reconcile done` |
| `lost_facts`, `names_missing_path`, `facts_against` | The facts check |
| `draft_glance`, `drop_deleted_files`, `PLACEHOLDER` | The mechanical part of a batch |
| `quality`, `Quality`, `report`, `Log`, `LOG_FILE` | The score, the log and the PR description |
