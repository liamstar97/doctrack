---
type: guide
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/guide
  - doctrack/status/active
  - doctrack/audience/human
aliases:
  - "Benchmarking Guide"
summary: "Procedural workflow for scoring a .doctrack/ vault and comparing runs using vault-evaluator (scripts/evaluate_vault.py)."
---
# Benchmarking Guide

Procedural workflow for scoring a `.doctrack/` vault and comparing runs using [[features/vault-evaluator|vault-evaluator]] (`scripts/evaluate_vault.py`). To check a CLI change against a pinned project and a stored baseline, use [[features/vault-regression-eval|vault-regression-eval]] (`eval/run.py`, documented in `eval/README.md`).

## 1. Score a vault

Use `uv` (with `pyyaml`) or a Python environment with `pyyaml` installed:

```bash
uv run --with pyyaml python3 scripts/evaluate_vault.py . --print --source crates scripts
```

To save a report into `benchmarks/local/` (gitignored for scratch runs) or `benchmarks/` (for committed baseline runs):

```bash
uv run --with pyyaml python3 scripts/evaluate_vault.py . -o benchmarks/local/self-run1.json --source crates scripts
```

## 2. Compare before and after skill changes

```bash
uv run --with pyyaml python3 scripts/evaluate_vault.py /path/to/project --compare benchmarks/dojo-parent-run2.json
```

The report compares note counts, feature/component/concept/decision/interface coverage, wikilink density, orphan counts, stray tags, and overall score.

## 3. Combine with `doctrack` CLI checks

`scripts/evaluate_vault.py` scores structural graph quality, while `doctrack` checks code↔doc symbol alignment and strict schema rules:

```bash
direnv exec . doctrack coverage
direnv exec . doctrack validate --all --strict
```

See [[features/vault-evaluator|vault-evaluator]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]], and [[guides/development|Development Guide]].
