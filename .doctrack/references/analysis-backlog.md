---
type: reference
original_path: docs/ANALYSIS.md
files:
  - docs/ANALYSIS.md
last_updated: "2026-12-11"
status: active
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Analysis Backlog Reference"
---
# Analysis Backlog Reference

Imported reference summary of `docs/ANALYSIS.md` (originally written 2026-07-26 against `62df95b`, unfrozen on 2026-11-30 per [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]]).

## Resolved in `bcc99a5` and v4.0.0

- **TypeScript query & `dt-index` correctness**: Fixed invalid `class_declaration` capture, incremental relinking, confidence verification (`is_verified()`), component-suffix path matching (`ref_matches_path`), identifier-boundary drift checking (`mentions_identifier`), fenced-block stripping (`strip_fenced_blocks`), and percent-decoded LSP URIs (`to_file_path`).
- **v4.0.0 CLI & skill upgrades**: Resolved **B3/B4/B7** in part by adding `--json` structured CLI output across all subcommands, adding `crates/dt-cli/tests/cli_integration.rs` covering CLI queries, `mv`, `setup-hooks`, and `migrate`, and aligning all crates and skill metadata at `4.0.0`.

## Remaining open backlog

- **B1**: Replace hardcoded `skip_dirs` in `build_file_lookup` with `.gitignore`-aware `ignore` crate walking.
- **B2**: Disambiguate `SymbolId` beyond `(file, name)` so overloaded methods do not collide.
- **B5–B6**: Reproducible skill benchmarks + Maven/git-submodule monorepo detection and OpenAPI spec generation.
- **B8**: Harden `split_frontmatter` against `---` inside YAML scalars or longer fences.
- **B9**: Add unit tests for `scripts/evaluate_vault.py` and `dt-lsp` handlers.

## Related notes

- [[features/dt-index|dt-index]]
- [[features/dt-cli|dt-cli]]
- [[features/dt-lsp|dt-lsp]]
- [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
- [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]
