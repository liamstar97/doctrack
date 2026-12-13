# Contributing to Doctrack

## Repository structure

```
doctrack/
├── .doctrack/                    # Self-tracked Obsidian knowledge graph vault
├── crates/
│   ├── dt-index/                 # The code↔doc index. Everything else wraps this.
│   │   ├── src/vault.rs          #   Parse notes: frontmatter, refs, wikilinks, idents
│   │   ├── src/symbols.rs        #   Tree-sitter symbol extraction, per language
│   │   ├── src/matching.rs       #   Link notes to symbols across three confidence tiers
│   │   ├── src/cache.rs          #   Atomic mtime/size symbol cache (.doctrack/.cache/)
│   │   ├── src/validate.rs       #   Shared file-ref, wikilink, tag, and Mermaid validator
│   │   ├── src/index.rs          #   The maps, resolution, and incremental updates
│   │   └── tests/                #   Fixture-based end-to-end tests
│   ├── dt-cli/                   # CLI indexer, validator, mover, hooks, migrator (`doctrack`)
│   ├── dt-lsp/                   # LSP server for editors (`doctrack-lsp`)
│   └── dt-watch/                 # File watcher feeding incremental index updates
├── skills/doctrack/
│   ├── SKILL.md                  # Lean agent skill entrypoint (agentskills.io standard)
│   └── references/               # Progressive-disclosure templates, init, migrations, harnesses
├── eval/                         # Pinned-fixture vault regression checks (eval/README.md)
├── scripts/
│   ├── evaluate_vault.py         # Vault quality benchmarking
│   └── install.mjs               # Zero-dep `npx github:Imminent-Latency/doctrack` installer
├── install.sh                    # POSIX single-command installer
├── install.ps1                   # Windows PowerShell single-command installer
├── package.json                  # `npx` package manifest (`doctrack-installer`)
├── benchmarks/                   # Recorded benchmark runs
├── docs/ANALYSIS.md              # Architecture and known-issue backlog
├── AGENTS.md                     # Canonical agent instructions (`CLAUDE.md` -> `@AGENTS.md`)
├── .envrc                        # Optional direnv config (local binaries + DOCTRACK_ROOT)
└── .github/workflows/
    ├── ci.yml                    # fmt, clippy, test, release build, self-vault validate
    └── release.yml               # Multi-platform release archives + checksums on `v*` tags
```

## Architecture

Doctrack has two halves that are worth keeping straight.

**The skill** (`skills/doctrack/SKILL.md` + `skills/doctrack/references/`) defines
the knowledge graph: what notes to create, what frontmatter, what wikilinks,
what tags. Agents read and write `.doctrack/` using native file tools and
invoke the `doctrack` CLI for indexing, validation, backlink-safe moves, and
refresh planning.

**The Rust workspace** builds a bidirectional index between code symbols and
vault notes, and exposes it two ways: as the harness-agnostic `doctrack` CLI
(`dt-cli`), and as an LSP server for editors (`dt-lsp`). The dependency order is
`dt-index ← dt-watch ← dt-lsp` and `dt-index ← dt-cli`; `dt-index` has no
knowledge of CLI flags, harnesses, or LSP and should stay that way.

### How linking works

`Index::build` runs four phases: walk the project for a filename lookup table,
parse every vault note, extract symbols from every parseable source file (with
`.doctrack/.cache/` mtime/size caching), then link notes to symbols. Links carry
a `MatchConfidence`:

| Tier | Confidence | Source |
|------|-----------|--------|
| 1 | `Exact` | A file reference in frontmatter, a registry table, or a backtick path that resolves to a real file |
| 2 | `Strong` | A backtick identifier in prose matching a parsed symbol name |
| 3 | `Fuzzy` | Title-to-filename similarity, used only when the note has no `Exact` link |

**`Fuzzy` links are guesses.** Anything that reports documentation as fact —
coverage numbers, `impact`, "undocumented files" — must filter them out
with `MatchConfidence::is_verified()` or `Index::verified_docs_for_symbol`.

## Working on the Rust crates

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

CI runs all three, builds release binaries, validates this repository's `.doctrack/`
vault, and smoke-tests `scripts/evaluate_vault.py`. Keep it green.

### Adding a language

1. Add the `tree-sitter-*` grammar to `[workspace.dependencies]` and to
   `crates/dt-index/Cargo.toml`.
2. Add a `*_queries()` function and a `language_for()` arm in `symbols.rs`.
3. Add the extension to `SUPPORTED_EXTENSIONS`.
4. Add an `extracts_<language>_symbols` test.

Step 4 is not optional. A malformed tree-sitter query fails to compile at
runtime, which makes `extract_symbols` return `Err` for *every* file of that
language — and `Index::build` logs that at debug and carries on. TypeScript was
silently unsupported for exactly this reason until a test caught it. The
`every_language_query_compiles` test is the backstop.

### Testing against a real project

If you use `direnv` in this repo (`direnv allow`), `target/release` and
`target/debug` are automatically placed on `PATH` and `DOCTRACK_ROOT` is pinned
to the checkout. Otherwise export `PATH` manually:

```bash
cargo build --release
export PATH="$PWD/target/release:$PATH"

cd /path/to/some/project
doctrack --root "$(pwd)" coverage
doctrack --root "$(pwd)" validate --all
doctrack --root "$(pwd)" impact src/some/file.rs
doctrack-lsp --check "$(pwd)"          # full index dump, useful for debugging
```

Set `RUST_LOG=dt_index=debug` to see what the indexer skipped and why.

## Working on the skill

The skill follows the [Agent Skills](https://agentskills.io) progressive-disclosure
layout: keep `skills/doctrack/SKILL.md` concise (<500 lines, `description` ≤1,024
chars) and place deep templates, init phases, migrations, and harness guides
under `skills/doctrack/references/`.

| File | What it controls |
|------|-----------------|
| `skills/doctrack/SKILL.md` | Core schema, tag taxonomy, session/code/refresh loops, CLI table |
| `references/templates.md` | Note frontmatter/body templates, Mermaid and file-path rules |
| `references/init-workflow.md` | Resumable 4-phase init and monorepo workflow |
| `references/migrations.md` | Version history and v1/v2/v3 → v4 migration guides |
| `references/harness-integration.md` | Skill install, `AGENTS.md`, `setup-hooks`, `doctrack-lsp` |

Tips:

- Explain "why", not just "what" — agents follow instructions more reliably with reasoning.
- Keep wording model- and harness-agnostic.
- Test on real codebases, not mock projects.

### Measuring skill changes

`scripts/evaluate_vault.py` scores a vault on coverage, graph density, and
content quality, and can diff against a previous run:

```bash
uv run --with pyyaml python scripts/evaluate_vault.py /path/to/project -o benchmarks/myproject-run1.json
uv run --with pyyaml python scripts/evaluate_vault.py /path/to/project --compare benchmarks/myproject-run1.json
```

Committed runs live in `benchmarks/`. Record one before and after a substantive
skill change so the effect is visible rather than asserted.

### Regression checks for CLI changes

`eval/run.py` runs a doctrack binary on a pinned copy of a real project, scores
the vault it produces, and fails when a score is worse than
`eval/baselines/cue2code.json`. CI runs it on every pull request and writes the
comparison to the job summary. Run it locally after building:

```bash
python3 eval/run.py run --doctrack target/release/doctrack --baseline eval/baselines/cue2code.json
```

When a change improves a score on purpose, regenerate the baseline in the same
pull request. [eval/README.md](eval/README.md) explains each check and how to
add one.

## Areas for contribution

See [docs/ANALYSIS.md](docs/ANALYSIS.md) for the current backlog with severity
and rationale. Broad themes:

**Index quality** — confidence calibration, better ambiguity handling, respecting
`.gitignore` during the project walk.

**Knowledge graph** — new node types (risks, planned work), better concept
detection during init, extracting decisions from commit messages.

**Monorepo support** — Bazel and Pants detection, cross-package dependency
tracking. Note that Maven multi-module and git-submodule layouts were missed in
the last recorded benchmark run.

**Language coverage** — more grammars, framework-specific documentation patterns.

**Migration** — smoother v1/v2/v3 → v4, and importing from JSDoc, Sphinx, and
similar.

## Submitting changes

1. Fork and branch.
2. Make the change. Add a test that fails without it.
3. `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check`
4. For skill changes, test against at least one real project and record a benchmark.
5. Open a PR describing what changed, why, and how you verified it.

## Publishing a release

`.github/workflows/release.yml` automatically builds archives for 5 targets (`aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`), generates `checksums.txt`, attaches `install.sh` and `install.ps1`, and publishes a GitHub Release whenever a matching `v*` tag is pushed:

1. Ensure `[workspace.package].version` in `Cargo.toml` and `version` in `package.json` match `X.Y.Z`.
2. Verify CI and vault checks locally.
3. Tag and push:
   ```bash
   git tag -a vX.Y.Z -m "Doctrack vX.Y.Z"
   git push origin vX.Y.Z
   ```
