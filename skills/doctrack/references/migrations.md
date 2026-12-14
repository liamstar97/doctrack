# Version History & Migrations

Current schema version: **`4.1.0`** (CLI and skill: **`4.3.0`**).

## Version History

| Version | Key changes |
|---------|-------------|
| **1.x** | Filesystem-only (`.claude_docs/` + `docs/`). |
| **2.0** | Local Obsidian vault (`.doctrack/`), knowledge graph node types, Mermaid diagrams, `mcpvault` delegation. |
| **3.0** | Companion `doctrack-mcp` & `doctrack-lsp` Rust binaries with tree-sitter bidirectional index and Claude Code hooks. |
| **4.0** | Harness- & LLM-agnostic CLI-first `doctrack` binary, `agentskills.io` progressive disclosure, `AGENTS.md` standard, `doctrack/audience/agent`, Obsidian-accurate wikilinks, `mv`/`backlinks`, shared `.doctrack/.cache/`, multi-harness hooks, and `doctrack migrate`. |
| **4.1** | Obsidian-native notes: relationships as quoted link properties (`feature`, `depends_on`, `used_by`, `implements`, `related`), `aliases`, one-line `summary`, `_views.base` Bases views, callouts, `references/file-registry.md`, link notes in place of copied repo docs, one home for relationships, and validate warnings for dead Mermaid `internal-link` nodes, alias collisions and summaries over 40 words. |
| **4.2** | `doctrack obsidian` (`_map.canvas`, `_overview.md` folder hubs, shared bookmarks, color snippet and graph groups), escaped table link pipes (`[[a\|b]]`), `generated: true` with `generated_hash` (retiring `doctrack/audience/machine`), and validate warnings for unescaped table links, hand-edited generated notes, long bullets and long lists. |
| **4.3** | `doctrack reconcile` (plan/batch/done loop, fact preservation, mechanical fixes, and `doctrack.toml`), `doctrack resolve` and merge-driver conflict blocks with pre-commit conflict-marker checks, `local`/`central`/`external` vault modes, `doctrack nav` + LSP navigation and VS Code/Zed extensions, and architecture-first layered `_map.canvas` + per-feature `components/<feature>/_map.canvas` sub-maps. |

## Automated v2/v3 → v4 Migration (`doctrack migrate`)

Check whether migration is needed, preview changes non-destructively, then apply:

```bash
doctrack migrate --check     # exit 1 if legacy layout/notes need migration
doctrack migrate --dry-run   # preview every change safely first
doctrack migrate             # apply full migration
```

Optional two-phase flags (mutually exclusive):
- `doctrack migrate --harness-only`: migrates `AGENTS.md`, `CLAUDE.md`, `.mcp.json`, hooks, and `.doctrack/.gitignore` without modifying `.doctrack/**/*.md` frontmatter (keeps outdated branches conflict-free).
- `doctrack migrate --vault-only`: sweeps `doctrack/audience/claude` → `doctrack/audience/agent`, `doctrack_version` → `"4.1.0"` and the schema 4.1 link properties across `.doctrack/**/*.md` once active older branches have merged.

`doctrack coverage` (and `SessionStart` hooks) automatically detect unmigrated files or legacy `.mcp.json` / hook entries and surface a notice without modifying files.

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
4. **`.doctrack/` vault:** Appends `.cache/` to `.doctrack/.gitignore`, rewrites `doctrack/audience/claude` → `doctrack/audience/agent` strictly inside YAML frontmatter, updates `doctrack_version: "4.1.0"`, and validates the vault.
5. **Schema 4.1 properties (frontmatter only, bodies untouched):**
   - `feature: slug` on non-feature notes and `related_features` entries become links (`"[[features/slug]]"`) when that feature note exists.
   - Bullets under a component's `## Relationships` heading are copied into `used_by` (Used by, Called by), `depends_on` (Depends on, Uses, Calls), `implements` (Implements, Interfaces) and `related` (anything else). `Part of` is skipped because `feature` already holds it. Existing properties are never overwritten. Links that the properties now carry are then removed from the body, so each relationship lives in one place. This covers `## Relationships`, `## Dependencies`, `## Related` and `## Related Documentation`, and links held in `feature` and `related_features` count too. A link with its own explanation stays, a bullet that reads as a sentence is left alone, and a bullet keeps its other links when only some repeat. The heading goes when nothing is left under it.
   - A drafted `summary` is the first sentence of the note's first prose paragraph; for a decision, of its `## Decision` section, so it says what was decided. The sentence is never shortened, so it keeps its last clause, list item and parentheticals. Dashes become commas. `doctrack validate` warns when a summary runs past 40 words, so rewrite those by hand rather than cut them. Summaries the 4.1.0 and 4.1.1 drafters wrote are redrafted; summaries anyone edited are kept.
   - A `references/` note whose `original_path` doc still exists in the repo is replaced by a short note with the doc's path, a link to it and a drafted summary. The copy is gone; the repo file is the source of truth, and validate flags the path if the doc moves.
   - The note's H1 title is added to `aliases` when it differs from the file name and no other note goes by that name.
   - A one-line `summary` is drafted from the first prose paragraph (skipping `## Status` sections, tables and lists). Review the drafts.
   - `.doctrack/_views.base` is written if missing.
   - In every note, a wikilink in a table row gets its alias pipe escaped (`[[a|b]]` becomes `[[a\|b]]`), with any padding a formatter put around the pipe removed. A bare pipe ends the table cell and breaks the link. This edits note bodies, outside fenced blocks and inline code.
   - `doctrack/audience/machine` becomes `doctrack/audience/agent`, and the note gets `generated: true`. A generated note with no `generated_hash` gets one for its current body, and a hash that matched before migrate changed the body is refreshed. A hash that already failed to match is kept, so validate still reports the hand edit.
   - Running migrate again changes nothing.
6. **Cleanup hints:** Detects optional legacy artifacts (`doctrack-mcp` on `PATH`, `.agents/skills/obsidian`) without deleting external/global state silently. A `.claude/skills/doctrack` symlink to `.agents/skills/doctrack` is the v4 layout and is kept; migrate suggests `doctrack install-skill` when that link is missing and `doctrack install-skill --force` when `.claude/skills/doctrack` is a separate copy.

## Merging Outdated Branches & Vault Conflict Resolution

1. **Migrate the outdated branch before merging `main`:** `doctrack migrate` is deterministic — running it on a pre-v4 branch produces identical frontmatter and instruction-file hunks so Git's 3-way merge auto-resolves them:
   ```bash
   git checkout old-feature-branch
   doctrack migrate
   git commit -am "Migrate branch to doctrack v4"
   git merge main
   ```
2. **Two-phase rollout for busy repos:** Run `doctrack migrate --harness-only` on `main` first (`0` existing vault notes touched), then run `doctrack migrate --vault-only` after older feature branches drain.
3. **Semantic Git merge driver:** Run `doctrack setup-hooks git` to configure `.doctrack/.gitattributes` (`*.md merge=doctrack`), `merge.doctrack.driver` (`doctrack merge-driver %O %A %B %P`, falling back to `git merge-file` when doctrack is not installed), `pre-commit`, and `pre-merge-commit`. During merges, `doctrack merge-driver` automatically resolves frontmatter conflicts (`doctrack_version` max, `last_updated` newest date, `tags` union normalizing `claude → agent`, 3-way set merge on `files:`) and merges sections and table rows. Where both sides changed the same part, it never writes git markers: it keeps both versions in a conflict block (`<!-- doctrack:conflict id=... -->` around a `> [!warning] Merge conflict` callout) and writes a ledger entry to `.doctrack/.conflicts/<id>.json`. `doctrack validate` warns `OPEN CONFLICT` for each block. Git still stops on its own for modify/delete and rename/rename, with no markers in the notes.
4. **Resolving divergent `.doctrack/` body prose:**
   1. Resolve **code conflicts first** so the source tree is final.
   2. Run `doctrack resolve --auto` to settle blocks the merged code already decides, then `doctrack resolve --list` for the rest. Check both versions of each block against the merged source code (never blindly blending contradictory claims) and settle it with `doctrack resolve --apply ID --take ours|theirs` or `--text FILE`. The apply is refused if the result drops a fact either side added; name a fact you mean to drop with `--drop FACT --reason "..."`. Use `--defer ID --note "..."` to leave it open, or `--flag ID --reason "..."` when only a person can decide. A conflict 14 days old or tried 3 times shows `NEEDS A DECISION` in `validate` and `refresh`. [resolve.md](resolve.md) has the full workflow.
   3. Run `doctrack migrate` (if legacy notes came in from the merged branch), `doctrack validate --all --strict`, and `doctrack refresh` to catch broken `[[wikilinks]]`, stale refs, or missing symbols.

## Version Checking During Session Init

Read `doctrack_version` from `.doctrack/_project.md`:
- **Missing** → v1.x filesystem docs (`.claude_docs/`). Offer v1 → v4 migration below.
- **`4.1.0`** → proceed normally.
- **`4.0.0`** → proceed; offer `doctrack migrate --vault-only --dry-run` to add the 4.1 link properties, aliases, summaries and Bases views.
- **Same major (`4.x`), older minor** → proceed and update stamp when touching `_project.md`.
- **`2.x` or `3.x`** → recommend `doctrack migrate --dry-run` (all existing `doctrack/audience/claude` notes remain valid until migrated).
- **Newer than skill** → warn user and proceed carefully.

## Manual v1 (`.claude_docs/`) → v4 Migration

1. Read legacy `.claude_docs/` files (index, features, components).
2. Create `.doctrack/` scaffold per [init-workflow.md](init-workflow.md).
3. Convert notes into `.doctrack/` with YAML frontmatter, `doctrack/` tags (`doctrack/audience/agent`), Mermaid diagrams, and `[[wikilinks]]`.
4. Extract implicit concepts, decisions, and interfaces, write `_project.md` and `AGENTS.md` (`+ @AGENTS.md`), and run `doctrack validate --all`.
5. Ask the user whether to archive or delete `.claude_docs/`.
