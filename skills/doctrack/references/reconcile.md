# Reconcile pass: bringing every note up to the current rules

A reconcile pass checks the notes in scope against the note rules and the code, then fixes them one batch at a time. It reads every note in scope and the code behind it, so on a big vault it costs a lot of agent time. `doctrack reconcile plan` prints the estimate.

## When to run one

Only when the user asks for it. `doctrack refresh` and `doctrack reconcile signal` may say a pass is recommended. Tell the user that line and the plan's estimate, and wait for their word. Never start a pass on your own, and never run `doctrack reconcile next --yes` before the user has said yes to the pass.

## Before the first batch

1. Work on a new branch. The whole pass goes into one PR.
2. Run `doctrack reconcile apply --mechanical` and commit the result on its own. It fixes what needs no judgment: properties, table links, retired tags, generated hashes, `doctrack_version`, and broken links with one note that fits.
3. Run `doctrack reconcile plan` (add `--full` to check every rule, or `--paths` to limit the scope). It writes batches, worst first, with existing notes before new ones.
4. Show the user the plan's summary and estimate. Go on only after they say yes.

## One batch at a time

1. Run `doctrack reconcile next --yes` the first time, then `doctrack reconcile next`. It hands out one batch and does the mechanical part first:
   - Paths to deleted files are dropped from `files:`, with the commit that deleted them.
   - Notes with no At a glance box get one drafted from the summary. Where the summary is missing or over 40 words, the box holds `TODO(doctrack)` for you to write.
   - The notes are saved, so `done` can check what changed.
2. For each note in the handout, read its findings and the rule text that comes with them. For `code-moved`, read the diff that comes with the note. For a code batch, read the files it lists. For a new-notes batch, write a note for each file in `new_files`, with a `files:` list and File Registry rows.
3. Fix the notes. Follow [writing.md](writing.md) for prose. Keep every fact: frontmatter list items, table rows, wikilinks and code references. A fact may move to another note. Rewording a bullet or a heading is fine.
4. When a fact is wrong for the code, remove it and give the reason when you run `done`: `--removed "code:src/old.rs" "the file was split into src/a.rs and src/b.rs"`. Pointing a reference at a missing file to the right file needs no reason.
5. Run `doctrack reconcile done <batch>`. It refuses the batch while a fact is lost with no reason, a `TODO(doctrack)` is left, validate finds an error, a judgment finding is still open, or a new file still has no note. Fix what it lists and run it again.
6. Use `--allow-findings` only when the user has agreed that a finding stays open, and say which in the PR.
7. Commit the batch on its own, so a reviewer can revert one batch without losing the rest. Then run `doctrack reconcile next` again.

If a session ends partway through, run `doctrack reconcile next`: it resumes the batch that was handed out and keeps every finished batch. `doctrack reconcile plan --restart` drops the progress and plans from scratch.

## When the pass is finished

1. `doctrack reconcile next` says every batch is done. After a pass with no `--paths`, `done` writes the rules version and the date of the pass to `doctrack.toml`.
2. Run `doctrack validate --all --strict`.
3. Run `doctrack reconcile report` and use it as the PR description. It lists the score before and after, every batch, every fact removed with its reason, every reference to a deleted file that was dropped, and the new notes.
4. Open the PR for the user to review. Don't merge it.

## Other commands

| Command | What it does |
|---|---|
| `doctrack reconcile score` | The quality score now, out of 100, with the share of notes that pass each rule |
| `doctrack reconcile facts --before <dir>` | Facts in a saved copy of the vault that no note holds now |
