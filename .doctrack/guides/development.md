---
type: guide
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/guide
  - doctrack/status/active
  - doctrack/audience/human
aliases:
  - "Development Guide"
summary: "Step-by-step workflow for building, testing, and running doctrack and doctrack-lsp locally."
---
# Development Guide

Step-by-step workflow for building, testing, and running `doctrack` and `doctrack-lsp` locally.

## 1. Enable `direnv`

This repository ships `.envrc`, which prepends `target/release` and `target/debug` to `PATH`, exports `DOCTRACK_ROOT="$PWD"`, and sources optional `.envrc.local` overrides.

```bash
direnv allow
```

Verify the local binaries take precedence over any global `~/.cargo/bin` install:

```bash
direnv exec . which doctrack
direnv exec . doctrack --version
```

## 2. Run CI checks locally

Run formatting, strict clippy, all workspace tests, the release binary build, and self-vault validation (matching `.github/workflows/ci.yml`):

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release --bins
direnv exec . doctrack validate --all --strict
```

The `vault-regression` job also runs the eval unit tests, the agent harness self-test, the seeded vault eval self-test (`python eval/run.py seeded selftest --doctrack target/release/doctrack`) and a scored run against the cue2code baseline. `eval/README.md` has the commands.

## 3. Test CLI and LSP against this or another vault

```bash
direnv exec . doctrack coverage
direnv exec . doctrack impact crates/dt-index/src/index.rs
direnv exec . doctrack validate features/dt-index.md
direnv exec . doctrack refresh
direnv exec . doctrack-lsp --check .
```

Set `RUST_LOG=dt_index=debug` (or put it in `.envrc.local`) to inspect skipped files and cache hits.

## 4. Publishing a release

Tagging `vX.Y.Z` (matching `Cargo.toml` and `package.json`) triggers `.github/workflows/release.yml`, which builds 5 target archives, generates `checksums.txt`, attaches `install.sh` and `install.ps1`, and publishes a GitHub Release consumed by `scripts/install.mjs`, `doctrack update`, and `cargo binstall`.

## 5. Adding a tree-sitter language

1. Add the `tree-sitter-*` crate to `Cargo.toml` and `crates/dt-index/Cargo.toml`.
2. Add a `*_queries()` function and `language_for()` arm in `crates/dt-index/src/symbols.rs`.
3. Add the extension to `SUPPORTED_EXTENSIONS` in `crates/dt-index/src/symbols.rs`.
4. Add an extraction test alongside `every_language_query_compiles`.

See [[features/dt-index|dt-index]], [[features/dt-cli|dt-cli]], [[features/dt-lsp|dt-lsp]], [[guides/benchmarking|Benchmarking Guide]], and [[references/contributing|Contributing Guide]].
