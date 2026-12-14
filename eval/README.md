# Vault evaluator

The evaluator shows what a doctrack change does to a real vault. It copies a pinned project, runs a doctrack binary on it, scores the vault that comes out, and compares the scores with a stored baseline. CI runs it on every push and pull request and fails when a score gets worse.

`scripts/evaluate_vault.py` is a different tool. It scores any vault's graph shape (density, orphans, depth) once. This evaluator scores the same input every time, so a change in a number comes from the doctrack change and not from a different vault.

## Quick start

```bash
cargo build --release --bin doctrack
python3 eval/run.py run --doctrack target/release/doctrack --baseline eval/baselines/cue2code.json
```

It needs Python 3.10 or later, `pyyaml`, `git` and `tar`. The first run fetches the fixture (about 17 MB) into `~/.cache/doctrack-eval/`. Set `DOCTRACK_EVAL_CACHE` to put it elsewhere. Later runs take a few seconds.

The exit code is 0 when nothing got worse, 1 when a check got worse than the baseline, and 2 when the run failed.

## Commands

- `run --doctrack BIN [--fixture NAME]` copies the fixture to a temp directory, makes it a one-commit git repository, runs the fixture's doctrack steps (`migrate --vault-only` for cue2code), scores the vault, and counts the issues `doctrack validate --all` reports. Add `--keep` to keep the copy for inspection, or `--fixture-dir PATH` to use a local checkout instead of fetching. `--mode-round-trip` then moves the vault to personal mode and back with `doctrack mode`, scores it again and exits 1 if any score changed. `--reconcile-check` then runs `doctrack reconcile plan --full` twice and `doctrack reconcile apply --mechanical` twice. It exits 1 if the two plans list different batches, the second apply changes any vault file, a note is gone, or any score is worse after the fixes. CI runs it with both. Every run also records `doctrack reconcile signal` as info-only `reconcile.*` metrics.
- `score PATH` scores a project's vault as it is, with no doctrack steps. Use it on a vault an agent wrote, such as a cue2code pull request. Add `--doctrack BIN` to also count that binary's validator issues.
- `compare BASE.json NEW.json` prints both reports side by side and exits 1 on a regression. `--no-fail` prints without failing.
- `list` prints every check with its direction and tolerance.
- `seeded build | run | score | selftest` is the seeded vault eval, described below.

`run` and `score` take `--out FILE` to write the JSON report, `--baseline FILE` to compare with a stored report, `--markdown FILE` to append a Markdown table (CI passes `$GITHUB_STEP_SUMMARY`), `--label` to name the run in tables, `--only ID...` to run some checks, and `--json` to print the report.

To compare two doctrack versions:

```bash
python3 eval/run.py run --doctrack /path/to/old/doctrack --label old --out benchmarks/local/old.json
python3 eval/run.py run --doctrack target/release/doctrack --label new --out benchmarks/local/new.json
python3 eval/run.py compare benchmarks/local/old.json benchmarks/local/new.json
```

## The fixture

`eval/fixtures.json` names each fixture, its repository and the full commit to use. The one fixture today is `cue2code` at `64c27a0`: 982 tracked files and 152 notes written with doctrack 4.0.0, the commit that cue2code pull request 56 started from. Running doctrack 4.1.0's `migrate` on it reproduces 96 of the 152 notes in that pull request exactly. The other notes differ because an agent edited them after the migration.

The fixture is fetched at run time and never copied into this repository. cue2code has no license file, and a copy would add 17 MB. If the repository becomes private or the commit disappears, the CI job fails at the fetch step. To fix that, pin a new commit or add another fixture.

To add a fixture, add an entry with `repo`, `commit` (the full 40-character hash), `description` and `steps` (doctrack arguments, one list per command), then generate a baseline for it.

## What each check measures

Every check works on the files themselves. None of them use the doctrack under test, so a check means the same thing when a change makes the validator louder or quieter. The `validator.*` rows come from the binary under test and are for information only.

| Check | Direction | Counts |
| --- | --- | --- |
| `notes_missing_summary` | lower | Notes other than `_project.md` with no `summary` property. |
| `summaries_cut_off` | lower | Summaries cut short mid-thought: they end in an ellipsis or have no closing punctuation. |
| `summaries_over_40_words` | lower | Summaries over 40 words. doctrack validate warns about these, since the drafter keeps the whole sentence rather than cutting it. |
| `summaries_drop_sentence_end` | lower | Summaries that end cleanly but are only the start of a longer body sentence, leaving out its last clause or list item. Any dropped ending counts, including a parenthetical or what follows a colon, since doctrack keeps the whole sentence. |
| `decision_summaries_describe_context` | lower | Decision notes whose summary shares more words with the Context section than with the Decision section, shares under 30% of its words with the Decision section, or is missing. |
| `file_refs_missing` | lower | Paths in `files:`, File Registry rows and path-shaped code spans that match no tracked file and that no `.gitignore` excludes. |
| `file_refs_gitignored` | info | Paths that don't exist because `.gitignore` excludes them. A validator that reports these as stale raises false alarms. |
| `file_refs_ambiguous` | lower | Paths that don't exist as written and whose trailing part matches more than one file. |
| `file_refs_suffix_only` | info | Paths that resolve only by trailing part, to one file. |
| `imported_copies_drifted` | lower | Notes with `original_path` that copy the original document and no longer match it line for line. A short note that links to the original doesn't count. |
| `code_files_uncovered`, `code_files_covered_pct` | lower, higher | Tracked code files that no `files:` list or File Registry row names. Coverage is by path, not by symbol. The JSON breaks it down by top folder, with two levels for `packages/` and similar. |
| `registry_components_missing` | lower | Component names in File Registry tables with no component note. |
| `code_names_missing` | lower | Symbol-shaped code spans in note prose (`camelCase`, `PascalCase`, `snake_case`, `name()`) that appear nowhere in the tracked source. |
| `relationship_links_repeated` | lower | Links in a frontmatter link property that a Relationships, Dependencies or Related section lists again with nothing added. A link followed by its own explanation, such as the files it uses, is not counted. |
| `broken_wikilinks` | lower | Wikilinks that resolve to no note or vault file by path, file name or alias. |
| `table_links_unescaped_pipe` | lower | Wikilinks in table rows written `[[a|b]]` instead of `[[a\|b]]`. The bare pipe ends the cell, so the link breaks across two cells in Obsidian and on GitHub. |
| `prose_dashes` | lower | Rule 13 of `skills/doctrack/references/writing.md`: em dashes, en dashes and spaced hyphens in prose and summaries. |
| `prose_arrows` | lower | Rule 33: arrows used as words in prose. |
| `long_sentences` | lower | Rule 28: sentences over 40 words. |
| `bullets_over_60_words` | lower | Bullets over 60 words, wrapped lines included. Fenced code and callouts don't count, since a collapsed callout is where long detail belongs. `doctrack validate` warns about these as LONG BULLET. |
| `lists_over_15_items` | lower | Lists with more than 15 top-level items. `doctrack validate` warns about these as LONG LIST. |
| `notes_with_at_a_glance` | info | Notes that open with a summary callout (`> [!abstract]`, `[!summary]` or `[!tldr]`) before their first section. |
| `prose_words` | info | Words the writing checks read. Divide by it when a change adds or removes a lot of text. |
| `notes` | info | Notes in the vault, by type in the JSON. |

Prose means note bodies without frontmatter, fenced blocks (code, Mermaid, Bases), inline code, headings and tables. The writing checks also read `summary`. Notes marked `generated: true` are skipped by the writing checks and by `summaries_over_40_words`, since a generator, not a person, writes their text.

Each check returns up to five examples. A regression prints them, and the JSON report keeps them.

## Adding a check

1. Add a function to a file in `eval/checks/`, or add a new file there. Every `.py` file in that folder is loaded.
2. Decorate it with `@check`. Give it an id, a one-line description, a direction (`LOWER`, `HIGHER` or `INFO`), a group, and a tolerance if the number may wobble.
3. Return `Result(value, examples, detail)`. Read the vault through the `Context` it receives: `ctx.notes` (parsed notes with `frontmatter`, `body`, `prose`, `summary` and `sections()`), `ctx.tracked_files`, `ctx.code_files`, `ctx.registry_rows`, `ctx.file_refs()`, `ctx.resolve(link)`, `ctx.ignored(paths)` and `ctx.source_identifiers`.
4. Add a case to `eval/tests/fixture/` that trips the check, and its expected value to `EXPECTED` in `eval/tests/test_checks.py`. The test fails when a check has no expected value.
5. Regenerate the baseline (below) so the new check has a starting number.

```python
from doctrack_eval.core import LOWER, Context, Result, check, examples

@check("notes_without_heading", "Notes whose body has no H1 heading", direction=LOWER, group="structure")
def no_heading(ctx: Context) -> Result:
    bad = [n.path for n in ctx.notes if not n.body.lstrip().startswith("# ")]
    return Result(len(bad), examples(bad))
```

Run the unit tests with `python3 -m unittest discover -s eval/tests`.

## Updating the baseline

The baseline is the report for the doctrack on `main`. When a pull request improves a score on purpose, or trades one score for another, regenerate the baseline in that pull request so the next change is measured against the new numbers:

```bash
cargo build --release --bin doctrack
python3 eval/run.py run --doctrack target/release/doctrack --label "main ($(target/release/doctrack --version | cut -d' ' -f2))" --out eval/baselines/cue2code.json
```

Say in the pull request which numbers moved and why. A baseline that gets worse needs a reason a reviewer can check.

## Agent evals

Two more commands score an agent instead of a doctrack binary. Both build small git repos, merge two branches that disagree about the same vault note, and hand the result to the agent. They spend tokens, so CI doesn't run them. Run them by hand or on a schedule.

- `agent-resolve` runs the resolve skill on the golden set in `doctrack_eval/agent_cases.py`: 29 conflicts across sections, table rows, fields, the preamble and whole notes. Some the code decides, and some only a person can. The run fails when the agent drops a fact either side added or leaves a git marker. The share settled as expected, and how often it flags something the code decides, are compared with a baseline.
- `agent-interactive` plays a person working through three open conflicts with the agent. It checks that each message presents one conflict, every `path:line` link points at a real line, both versions are explained, and each choice is written through `doctrack resolve`.

The agent is a shell command. It runs inside the case repo with the prompt on stdin, `DOCTRACK_ROOT` set, and the doctrack under test first on `PATH`. Pass it with `--agent` or set `DOCTRACK_AGENT_CMD`:

```bash
export DOCTRACK_AGENT_CMD='claude -p --permission-mode acceptEdits'
python3 eval/run.py agent-resolve --doctrack target/release/doctrack --transcripts eval-transcripts/
python3 eval/run.py agent-interactive --doctrack target/release/doctrack --transcripts eval-transcripts/
```

`--transcripts DIR` keeps what the agent said in each case, so a person can read a sample for clarity. `--cases ID...` runs some cases, `--keep` keeps the case repos, and `--timeout` limits each agent call (900 seconds by default). Both commands take the same `--out`, `--baseline`, `--markdown` and `--label` flags as `run`.

There is no committed baseline yet. The first real run makes one:

```bash
python3 eval/run.py agent-resolve --doctrack target/release/doctrack --label "first run" --out eval/baselines/agent-resolve.json
```

`agent/scripted_agent.py` is a stand-in agent with no model behind it, used to test the harness. CI runs it in `tests/test_agent_eval.py`: the `good` mode must pass every case and the `sloppy` mode, which deletes conflict blocks by hand, must fail.

## Seeded vault eval

`seeded` puts an agent through a whole reconcile pass on a copy of the fixture with known faults added, and scores what it leaves. Each fault has one right answer:

- **Wrong references.** A path in a note's body is changed to a file that doesn't exist, such as `lib/aoc-types_old.ts` for `lib/aoc-types.ts`. Only pointing it back at the real file counts as fixed. Removing it does not.
- **Long summaries.** A note's summary gets a stale second half that takes it over 40 words. It counts as fixed when the summary is 40 words or fewer and the stale half is gone.
- **New files.** Three code files under `packages/seeded/` have no note. They count as fixed when a note's `files:` list or a File Registry row names each one.

The report gives the share of faults fixed, facts lost (any fact the vault held before the faults went in that no note holds after, unless the reconcile log gives a reason; must be 0), evaluator scores that got worse over the pass (must be 0), `doctrack reconcile score` before and after, and the tokens and time the agent used against the plan's estimate. The first target for the estimate is within 25% (issue 19). The agent reports its tokens by writing `{"input_tokens": N, "output_tokens": N}` to the file `DOCTRACK_EVAL_USAGE_FILE` names. Without that file the token rows are empty.

```bash
export DOCTRACK_AGENT_CMD='claude -p --permission-mode acceptEdits'
python3 eval/run.py seeded run --doctrack target/release/doctrack --transcript eval-transcripts/seeded.txt
```

`--scope seeded` (the default) plans only the seeded notes and files, so a run costs about 80,000 tokens by the plan's estimate. `--scope all` plans the whole vault, which is the pass a real cue2code PR would be: about 700,000 tokens. `--per-kind N` sets how many wrong references and long summaries go in (4 by default).

To run an agent by hand, `seeded build --out-dir DIR` makes the copy, plans the pass and prints the copy's path. Run the agent there, then `seeded score --out-dir DIR [--usage FILE] [--seconds N]` scores it.

`seeded selftest` runs `agent/scripted_reconcile_agent.py`, which reads the answers from the manifest and so has no model behind it. It must fix every fault, lose no fact and make no score worse, or the harness is broken. CI runs it in the vault regression job. The seeded copy is built from the pinned fixture each time and is never committed.
