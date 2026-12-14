---
feature: vault-evaluator
type: feature
doctrack_version: "4.1.0"
files:
  - scripts/evaluate_vault.py
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "scripts/evaluate_vault.py is a standalone Python benchmark tool that evaluates any .doctrack/ vault across node coverage, graph density, content depth, Mermaid compliance, tag taxonomy, frontmatter completeness, file-registry coverage, component depth, and staleness."
---
# vault-evaluator

## Purpose

`scripts/evaluate_vault.py` is a standalone Python benchmark tool that evaluates any `.doctrack/` vault across node coverage, graph density, content depth, Mermaid compliance, tag taxonomy, frontmatter completeness, file-registry coverage, component depth, and staleness.

## Architecture

```mermaid
flowchart TD
    Load[load_notes] --> Graph[analyze_graph]
    Load --> Quality[analyze_content_quality]
    Load --> Tags[analyze_tags]
    Load --> FM[analyze_frontmatter]
    Load --> Reg[analyze_file_registry]
    Load --> Depth[analyze_component_depth]
    Load --> Stale[analyze_staleness]
    Graph --> Score[compute_scores]
    Quality --> Score
    Tags --> Score
    FM --> Score
    Score --> Compare[compare_reports]
```

## Key Files

- `scripts/evaluate_vault.py` — Implements `parse_frontmatter`, `find_vault`, `find_project_root`, `load_notes` (skipping `.obsidian` and `.cache`), `classify_note`, `extract_wikilinks`, `normalize_link_target`, `analyze_graph`, `analyze_content_quality`, `analyze_tags`, `analyze_frontmatter`, `analyze_file_registry`, `analyze_component_depth`, `analyze_staleness`, `compute_scores`, `compare_reports` (using `delta`), `evaluate`, `print_summary`, and `main`.

## Dependencies

- **Internal**: Evaluates vaults structured by [[features/doctrack-skill|doctrack-skill]] and complements [[features/dt-cli|dt-cli]] validation checks.
- **Concepts**: [[concepts/knowledge-graph-schema|Knowledge Graph Schema]].
- **Guides**: [[guides/benchmarking|Benchmarking Guide]], [[guides/development|Development Guide]].
- **External**: Python 3 standard library + `pyyaml`.

## API Surface

CLI: `evaluate_vault.py <path> [-o report.json] [--print] [--source dirs...] [--compare prev.json] [--doctrack BIN]`. Computes weighted `scores.overall` from `coverage` (15%), `density` (25%), `quality` (20%), `component_depth` (15%), `diagram_coverage` (10%), and `frontmatter` (15%). When a doctrack binary is on PATH, in `DOCTRACK_BIN` or given with `--doctrack`, `reconcile_signal` adds the output of `doctrack reconcile signal` under `reconcile` and prints whether a pass is recommended. It never runs a pass.

## Notes

CI runs `py_compile` and a smoke test of `scripts/evaluate_vault.py` against a minimal vault on every push and PR. To measure a doctrack change on a fixed input and catch regressions, use [[features/vault-regression-eval|vault-regression-eval]]. See [[guides/benchmarking|Benchmarking Guide]] for benchmark diffing instructions.
