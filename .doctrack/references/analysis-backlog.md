---
type: reference
original_path: docs/ANALYSIS.md
files:
  - docs/ANALYSIS.md
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/claude
---
# Analysis Backlog Reference

Imported reference summary of `docs/ANALYSIS.md` (originally written 2026-07-26 against `62df95b`, unfrozen on 2026-11-30 per [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]]).

## Resolved in `bcc99a5`

- **TypeScript query fix**: Fixed invalid `class_declaration` capture in `crates/dt-index/src/symbols.rs` and added `every_language_query_compiles` plus per-language extraction tests.
- **Incremental relinking**: Wired `unlink_note`, `set_symbols`, `relink_notes_for_file`, `remove_note`, and `remove_code_file` through `dt-index`, `dt-watch`, `dt-mcp`, and `dt-lsp`.
- **Confidence separation**: Added `MatchConfidence` to `DocLink` and filtered factual outputs through `is_verified()` and `verified_docs_for_symbol`.
- **Path & symbol precision**: Added component-suffix path matching (`ref_matches_path`), identifier-boundary drift checking (`mentions_identifier`), whole-project indexing, fenced-block stripping (`strip_fenced_blocks`), and percent-decoded LSP URIs (`to_file_path`).

## Active open backlog (B1–B9)

- **B1**: Replace hardcoded `skip_dirs` in `build_file_lookup` with `.gitignore`-aware `ignore` crate walking.
- **B2**: Disambiguate `SymbolId` beyond `(file, name)` so overloaded methods do not collide.
- **B3**: Return structured content alongside prose markdown from `doctrack-mcp` tools.
- **B4**: Add automated test coverage for `dt-mcp` (especially `setup_hooks`) and `dt-lsp`.
- **B5**: Make skill benchmarking reproducible without private external repos.
- **B6**: Address benchmark gaps (Maven/git-submodule monorepo detection, stray tag suppression, OpenAPI spec generation).
- **B7**: Align crate (`0.1.0`) and skill (`3.0.0`) version compatibility checks.
- **B8**: Harden `split_frontmatter` against `---` inside YAML scalars or longer fences.
- **B9**: Add unit tests for `scripts/evaluate_vault.py`.

## Related notes

- [[features/dt-index|dt-index]]
- [[features/dt-mcp|dt-mcp]]
- [[features/dt-lsp|dt-lsp]]
- [[concepts/tiered-confidence-matching|Tiered Confidence Matching]]
- [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]]
