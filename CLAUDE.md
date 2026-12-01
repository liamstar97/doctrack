# Doctrack

This project maintains a knowledge graph in `.doctrack/` (Obsidian vault).

## BEFORE writing any code

You MUST read relevant documentation before planning or implementing changes:

1. Read `.doctrack/_project.md` for project structure and module map
2. Search the vault for features related to the code you'll touch:
   - Use `mcp__obsidian__search_notes` or `mcp__doctrack__docs_for_file` with the module/feature/file
   - Read the matching feature note and its component notes
3. Check `.doctrack/concepts/` for cross-cutting patterns that may affect your approach
4. Check `.doctrack/decisions/` for past choices and rejected alternatives — do NOT re-propose
   approaches that were already considered and rejected

This context prevents duplicate work, respects architectural decisions, and ensures
your changes align with existing patterns.

## AFTER modifying code files

You MUST update the knowledge graph to reflect your changes:

1. Update the feature note if the feature's architecture, dependencies, or API changed
2. Update or create component notes for any modules/files you modified or added
3. Create a decision note if you made a non-trivial design choice — include
   alternatives you considered and why you rejected them
4. Update interfaces if contracts between modules changed
5. Create a concept note if you introduced a new cross-cutting pattern
6. Update `.doctrack/_project.md` file registry if you added new source files

Do NOT skip documentation updates. The knowledge graph is how future sessions
understand this codebase without re-reading source files.

## Vault connection

- Vault path: `.doctrack/`
- MCP servers: configured in `.mcp.json` (`obsidian` for vault I/O, `doctrack` for code↔doc index)
- If MCP tools are unavailable: read/write `.doctrack/` files directly from filesystem

# Development

- **Workspace layout**: Rust 2024 workspace with four crates (`dt-index ← dt-watch ← {dt-mcp, dt-lsp}`), the Claude Code skill in `skills/doctrack/SKILL.md`, and the vault evaluator in `scripts/evaluate_vault.py`.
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
  direnv exec . doctrack-mcp --coverage
  direnv exec . doctrack-lsp --check .
  uv run --with pyyaml python3 scripts/evaluate_vault.py . --print --source crates/ --source scripts/
  ```
