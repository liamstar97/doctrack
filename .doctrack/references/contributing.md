---
type: reference
original_path: CONTRIBUTING.md
files:
  - CONTRIBUTING.md
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Contributing Reference"
---
# Contributing Reference

Imported reference summary of `CONTRIBUTING.md` covering repository layout, crate dependency discipline, testing expectations, and progressive-disclosure skill authoring guidelines.

## Key points

- **Repository layout**: Rust workspace under `crates/` (`dt-index`, `dt-watch`, `dt-cli`, `dt-lsp`), skill in `skills/doctrack/SKILL.md` + `skills/doctrack/references/`, vault evaluator in `scripts/evaluate_vault.py`, committed benchmarks in `benchmarks/`, backlog in `docs/ANALYSIS.md`, and CI in `.github/workflows/ci.yml`.
- **Dependency boundary**: `dt-index ← dt-watch ← dt-lsp` and `dt-index ← dt-cli`. `dt-index` remains free of CLI, harness, and LSP dependencies.
- **Verification**: Changes must pass `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, and `doctrack validate --all --strict`.
- **Language additions**: Require grammar crate wiring, `*_queries()` + `SUPPORTED_EXTENSIONS` updates in `crates/dt-index/src/symbols.rs`, and a matching extraction test guarded by `every_language_query_compiles`.

## Related notes

- [[guides/development|Development Guide]]
- [[guides/benchmarking|Benchmarking Guide]]
- [[features/dt-index|dt-index]]
- [[references/analysis-backlog|Repository Analysis & Open Backlog]]
- [[references/readme|README Reference]]
