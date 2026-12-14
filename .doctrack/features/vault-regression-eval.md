---
feature: vault-regression-eval
type: feature
doctrack_version: "4.1.0"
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
  - eval/doctrack_eval/agent_eval.py
  - eval/doctrack_eval/agent_cases.py
  - eval/agent/scripted_agent.py
  - eval/tests/test_agent_eval.py
  - eval/doctrack_eval/seeded.py
  - eval/agent/scripted_reconcile_agent.py
  - eval/tests/test_seeded.py
last_updated: "2026-12-14"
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
- `eval/doctrack_eval/core.py` defines `Check`, `Result`, the `@check` decorator, `load_checks`, `Note` (with `prose`, `summary` and `sections()`; `prose` skips callout titles and quote markers) and `Context`, which every check reads.
- `eval/doctrack_eval/cli.py` implements the `run`, `score`, `compare` and `list` commands, the validator counts from `doctrack validate --all --json`, and the text and Markdown tables. `run --mode-round-trip` (`mode_round_trip`) then moves the vault to personal mode and back with `doctrack mode` in a temp data folder, scores it again and exits 1 if any score changed.
- `run --reconcile-check` (`reconcile_check`) runs `reconcile plan --full` and `reconcile apply --mechanical` twice each and exits 1 if the plans differ, the second apply changes a vault file, a note is removed, or a score is worse. `reconcile_metrics` records `doctrack reconcile signal` as info-only `reconcile.*` metrics on every run. CI runs it with both options.
- `nav_metrics` reads `doctrack nav --json` on every run and in the mode round trip. `nav.key_symbols_unique_pct` and `nav.components_with_refs_pct` are scored and may not drop. `nav.resolved`, `nav.ambiguous`, `nav.missing`, `nav.moved` and `nav.stale` are info only. A binary without `nav` adds no metrics.
- `eval/checks/` holds one file per group: summaries, file references, structure, coverage, code names and writing rules.
- `eval/tests/test_checks.py` runs every check on `eval/tests/fixture/` and compares hand-counted values.
- `eval/doctrack_eval/agent_cases.py` holds the golden conflicts for the agent evals: 29 merges with the outcome each should have, and the scripted person for the interactive session.
- `eval/doctrack_eval/agent_eval.py` builds a git repo per case, runs the agent command in it, and scores the result with `doctrack resolve --check`. It implements the `agent-resolve` and `agent-interactive` commands.
- `eval/agent/scripted_agent.py` is a stand-in agent with no model, used to test the harness.
- `eval/tests/test_agent_eval.py` tests the link and transcript parsing, and with `DOCTRACK_BIN` set runs the harness with the scripted agent.
- `eval/doctrack_eval/seeded.py` is the seeded vault eval behind `run.py seeded build|score|run|selftest`. It adds known faults to the migrated cue2code vault (stale file references, long summaries and three new files with no note), plans a pass and runs an agent through `doctrack reconcile next` and `done`.
- The seeded score has faults fixed, facts lost without a reason, evaluator regressions, the quality score, and the token estimate next to what the agent reported.
- `eval/agent/scripted_reconcile_agent.py` is a stand-in agent with no model for the seeded eval. `seeded selftest` runs it in CI.
- `eval/tests/test_seeded.py` tests fault injection and scoring on the small fixture.

## Dependencies

- **Internal**: Runs the `migrate` and `validate` commands of [[features/dt-cli|dt-cli]]. The writing checks count rules 13, 28 and 33 of the writing rules bundled in [[features/doctrack-skill|doctrack-skill]].
- **External**: Python 3.10 or later, `pyyaml`, `git` and `tar`. The fixture repository is fetched over HTTPS at run time.

## Notes

The agent evals and a seeded run with a real model spend tokens, so they run by hand or on a schedule and have no committed baseline yet. CI runs the unit tests, the agent harness self-test with the scripted agent, the seeded eval self-test, and a scored run against the baseline in the `vault-regression` job and writes the comparison to the job summary. `eval/README.md` lists every check, how to add one, and how to regenerate the baseline.
