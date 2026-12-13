# Development

- **Workspace layout**: Rust 2024 workspace (`dt-index ← dt-watch ← dt-lsp` and `dt-index ← dt-cli`), the [Agent Skills](https://agentskills.io)-compliant skill in `skills/doctrack/SKILL.md` (+ `skills/doctrack/references/`), the vault evaluator in `scripts/evaluate_vault.py`, and the pinned-fixture regression checks in `eval/` (see `eval/README.md`).
- **`direnv` environment**: Run `direnv allow` once per checkout. `.envrc` prepends `target/release` and `target/debug` to `PATH`, sets `DOCTRACK_ROOT="$PWD"`, and sources optional gitignored `.envrc.local` overrides.
- **CI checks** (run before committing Rust changes):
  ```bash
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo build --workspace --release --bins
  ```
- **Vault checks**:
  ```bash
  direnv exec . doctrack validate --all --strict
  direnv exec . doctrack coverage
  direnv exec . doctrack refresh
  direnv exec . doctrack-lsp --check .
  uv run --with pyyaml python3 scripts/evaluate_vault.py . --print --source crates scripts
  uv run --with pyyaml python3 eval/run.py run --doctrack target/release/doctrack --baseline eval/baselines/cue2code.json
  ```

<!-- doctrack:start -->
## Doctrack

This project maintains a codebase knowledge graph in `.doctrack/` (Obsidian vault).

### Before writing code
1. Read `.doctrack/_project.md` for project layout and feature/component map.
2. Run `doctrack docs <file>` or `doctrack search <query>` to load relevant feature/component notes.
3. Check `.doctrack/concepts/` and `.doctrack/decisions/` for cross-cutting patterns and rejected alternatives.

### After modifying code
1. Run `doctrack impact <file>` to identify affected vault notes. A new file shows none: no note covers it yet.
2. For each new module, write a component note under `.doctrack/components/<feature>/` that lists its files in `files:`, then add File Registry rows for those files. A registry row must name a note that exists.
3. Update impacted feature/component notes, interfaces, or decision records and refresh `last_updated`.
4. Write note prose by the writing rules in the doctrack skill (`references/writing.md`).
5. Rename notes safely with `doctrack mv <old> <new>` and verify with `doctrack validate --all`.

### CLI
- `doctrack coverage` — vault stats and undocumented files
- `doctrack refresh` — prioritized stale-doc plan
- `doctrack validate --all` — check file refs, wikilinks, tags, and Mermaid
<!-- doctrack:end -->
