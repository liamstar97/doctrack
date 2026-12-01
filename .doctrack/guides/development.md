---
type: guide
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/guide
  - doctrack/status/active
  - doctrack/audience/human
---
# Development Guide

Step-by-step workflow for building, testing, and running `doctrack` locally.

## 1. Enable `direnv`

This repository ships `.envrc`, which prepends `target/release` and `target/debug` to `PATH`, exports `DOCTRACK_ROOT="$PWD"`, and sources optional `.envrc.local` overrides.

```bash
direnv allow
```

Verify the local binaries take precedence over any global `~/.cargo/bin` install:

```bash
direnv exec . which doctrack-mcp
direnv exec . doctrack-mcp --version
```

## 2. Run CI checks locally

Run formatting, strict clippy, all 45 workspace tests, and the release binary build (matching `.github/workflows/ci.yml`):

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release --bins
```

## 3. Test CLI and LSP against this or another vault

```bash
direnv exec . doctrack-mcp --coverage
direnv exec . doctrack-mcp --check-impact crates/dt-index/src/index.rs
direnv exec . doctrack-mcp --validate-note features/dt-index.md
direnv exec . doctrack-lsp --check .
```

Set `RUST_LOG=dt_index=debug` (or put it in `.envrc.local`) to inspect skipped files and ambiguity filtering.

## 4. Adding a tree-sitter language

1. Add the `tree-sitter-*` crate to `Cargo.toml` and `crates/dt-index/Cargo.toml`.
2. Add a `*_queries()` function and `language_for()` arm in `crates/dt-index/src/symbols.rs`.
3. Add the extension to `SUPPORTED_EXTENSIONS` in `crates/dt-index/src/symbols.rs`.
4. Add an extraction test alongside `every_language_query_compiles`.

See [[features/dt-index|dt-index]], [[features/dt-mcp|dt-mcp]], [[features/dt-lsp|dt-lsp]], [[guides/benchmarking|Benchmarking Guide]], and [[references/contributing|Contributing Guide]].
