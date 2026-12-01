---
type: guide
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/guide
  - doctrack/status/active
  - doctrack/audience/human
---
# Benchmarking Guide

Procedural workflow for scoring a `.doctrack/` vault and comparing runs using [[features/vault-evaluator|vault-evaluator]] (`scripts/evaluate_vault.py`).

## 1. Score a vault

Use `uv` (with `pyyaml`) or a Python environment with `pyyaml` installed:

```bash
uv run --with pyyaml python3 scripts/evaluate_vault.py . --print --source crates/ --source scripts/
```

To save a report into `benchmarks/local/` (gitignored for scratch runs) or `benchmarks/` (for committed baseline runs):

```bash
uv run --with pyyaml python3 scripts/evaluate_vault.py . -o benchmarks/local/self-run1.json --source crates/ --source scripts/
```

## 2. Compare before and after skill changes

```bash
uv run --with pyyaml python3 scripts/evaluate_vault.py /path/to/project --compare benchmarks/goose-opus.json
```

The report compares note counts, feature/component/concept/decision/interface coverage, wikilink density, orphan counts, stray tags, and overall score.

## 3. Combine with `doctrack-mcp` checks

`scripts/evaluate_vault.py` scores structural graph quality, while `doctrack-mcp` checks code↔doc symbol alignment:

```bash
direnv exec . doctrack-mcp --coverage
```

See [[features/vault-evaluator|vault-evaluator]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]], and [[guides/development|Development Guide]].
