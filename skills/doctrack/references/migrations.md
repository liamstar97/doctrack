# Version History & Migrations

Current schema and skill version: **`4.0.0`**.

## Version History

| Version | Key changes |
|---------|-------------|
| **1.x** | Filesystem-only (`.claude_docs/` + `docs/`). |
| **2.0** | Local Obsidian vault (`.doctrack/`), knowledge graph node types, Mermaid diagrams, `mcpvault` delegation. |
| **3.0** | Companion `doctrack-mcp` & `doctrack-lsp` Rust binaries with tree-sitter bidirectional index and Claude Code hooks. |
| **4.0** | Harness- & LLM-agnostic CLI-first `doctrack` binary, `agentskills.io` progressive disclosure, `AGENTS.md` standard, `doctrack/audience/agent`, Obsidian-accurate wikilinks, `mv`/`backlinks`, shared `.doctrack/.cache/`, multi-harness hooks, and `doctrack migrate`. |

## Automated v2/v3 → v4 Migration (`doctrack migrate`)

Run a non-destructive preview first, then apply:

```bash
doctrack migrate --dry-run
doctrack migrate
```

What `doctrack migrate` handles automatically:

1. **`.mcp.json`:** Removes `doctrack` and `obsidian` (`mcpvault`) server entries while preserving any other MCP servers (deletes `.mcp.json` only if empty).
2. **`.claude/settings.json`:** Upgrades legacy `doctrack-mcp` / `mcp__obsidian__*` hooks to `doctrack` CLI hooks matching direct `.doctrack/` edits, preserving unrelated hooks/settings.
3. **`CLAUDE.md` ↔ `AGENTS.md` (6-case collision-safe state machine):**
   - **Neither exists:** Creates `AGENTS.md` (marked `<!-- doctrack:start/end -->` block) and 1-line `CLAUDE.md` (`@AGENTS.md`).
   - **Only `AGENTS.md`:** Inserts/updates the marked block in `AGENTS.md` and creates `@AGENTS.md` shim in `CLAUDE.md` (unless `--no-claude-shim`).
   - **Only `CLAUDE.md`:** Creates `AGENTS.md`; if `CLAUDE.md` was Doctrack-only, replaces it with `@AGENTS.md`; if it had custom rules, strips *only* the cleanly bounded `# Doctrack` block and prepends `@AGENTS.md`.
   - **Symlink pair:** Updates only the real target in place, preserves the symlink, and advises replacing with `@AGENTS.md` for Windows compatibility.
   - **Both exist (`CLAUDE.md` already has `@AGENTS.md`):** Updates `AGENTS.md` and strips any duplicate clean `# Doctrack` block from `CLAUDE.md`.
   - **True collision (both real files, no `@AGENTS.md`):** Updates `AGENTS.md`, strips any cleanly bounded `# Doctrack` block from `CLAUDE.md`, preserves 100% of custom rules, prepends `@AGENTS.md` so Claude Code reads both, and prints a manual review notice. (If a file mentions `doctrack` without clean heading boundaries, nothing is deleted.)
4. **`.doctrack/` vault:** Appends `.cache/` to `.doctrack/.gitignore`, rewrites `doctrack/audience/claude` → `doctrack/audience/agent` strictly inside YAML frontmatter, updates `doctrack_version: "4.0.0"`, and validates the vault.
5. **Cleanup hints:** Detects optional legacy artifacts (`doctrack-mcp` on `PATH`, `.agents/skills/obsidian`, `.claude/skills/doctrack`) without deleting external/global state silently.

## Version Checking During Session Init

Read `doctrack_version` from `.doctrack/_project.md`:
- **Missing** → v1.x filesystem docs (`.claude_docs/`). Offer v1 → v4 migration below.
- **`4.0.0`** → proceed normally.
- **Same major (`4.x`), older minor** → proceed and update stamp when touching `_project.md`.
- **`2.x` or `3.x`** → recommend `doctrack migrate --dry-run` (all existing `doctrack/audience/claude` notes remain valid until migrated).
- **Newer than skill** → warn user and proceed carefully.

## Manual v1 (`.claude_docs/`) → v4 Migration

1. Read legacy `.claude_docs/` files (index, features, components).
2. Create `.doctrack/` scaffold per [init-workflow.md](init-workflow.md).
3. Convert notes into `.doctrack/` with YAML frontmatter, `doctrack/` tags (`doctrack/audience/agent`), Mermaid diagrams, and `[[wikilinks]]`.
4. Extract implicit concepts, decisions, and interfaces, write `_project.md` and `AGENTS.md` (`+ @AGENTS.md`), and run `doctrack validate --all`.
5. Ask the user whether to archive or delete `.claude_docs/`.
