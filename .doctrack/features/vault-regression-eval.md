---
feature: vault-regression-eval
type: feature
doctrack_version: "4.0.0"
files:
  - eval/run.py
  - eval/doctrack_eval/cli.py
  - eval/doctrack_eval/core.py
  - eval/doctrack_eval/fixtures.py
  - eval/checks/summaries.py
  - eval/checks/file_refs.py
  - eval/checks/structure.py
  - eval/checks/coverage.py
  - eval/checks/code_names.py
  - eval/checks/writing.py
  - eval/tests/test_checks.py
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "Runs a doctrack binary on a pinned copy of a real project, scores the vault it produces, and fails CI when a score is worse than the stored baseline."
---
# vault-regression-eval

## Purpose

`eval/run.py` measures what a doctrack change does to a real vault. It copies the project pinned in `eval/fixtures.json`, runs the fixture's doctrack steps on the copy, scores the vault with the checks in `eval/checks/`, and compares the scores with `eval/baselines/cue2code.json`. A score that moves the wrong way past its tolerance fails the run with exit code 1.

[[features/vault-evaluator|vault-evaluator]] scores the graph shape of any vault once. This feature scores the same input every run, so a moved number comes from the doctrack change.

## Architecture

```mermaid
flowchart TD
    Fixtures["eval/fixtures.json"] --> Materialize["fixtures.materialize"]
    Materialize --> Steps["doctrack migrate"]
    Steps --> Score["cli.score"]
    Checks["eval/checks"] --> Score
    Score --> Report["JSON report"]
    Report --> Compare["cli.compare"]
    Baseline["eval/baselines/cue2code.json"] --> Compare
```

## Key Files

- `eval/doctrack_eval/fixtures.py` fetches the pinned commit into `~/.cache/doctrack-eval/` once, then writes a fresh copy to a temp directory and commits it, so `git ls-files` and `git check-ignore` work in the checks.
- `eval/doctrack_eval/core.py` defines `Check`, `Result`, the `@check` decorator, `load_checks`, `Note` (with `prose`, `summary` and `sections()`) and `Context`, which every check reads.
- `eval/doctrack_eval/cli.py` implements the `run`, `score`, `compare` and `list` commands, the validator counts from `doctrack validate --all --json`, and the text and Markdown tables.
- `eval/checks/` holds one file per group: summaries, file references, structure, coverage, code names and writing rules.
- `eval/tests/test_checks.py` runs every check on `eval/tests/fixture/` and compares hand-counted values.

## Dependencies

- **Internal**: Runs the `migrate` and `validate` commands of [[features/dt-cli|dt-cli]]. The writing checks count rules 13, 28 and 33 of the writing rules bundled in [[features/doctrack-skill|doctrack-skill]].
- **External**: Python 3.10 or later, `pyyaml`, `git` and `tar`. The fixture repository is fetched over HTTPS at run time.

## Notes

CI runs the unit tests and a scored run against the baseline in the `vault-regression` job and writes the comparison to the job summary. `eval/README.md` lists every check, how to add one, and how to regenerate the baseline.
