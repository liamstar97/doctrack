# Project Initialization (`doctrack init`)

Use a **depth-first, write-as-you-go, resumable** workflow so progress survives context limits or interruptions. No external MCP server or session restart is required — read and write `.doctrack/` directly with native file tools, and use the `doctrack` CLI when installed.

## Pre-init Setup

1. **Check existing state:**
   - If `.claude_docs/` exists without `.doctrack/` → offer v1 migration ([migrations.md](migrations.md)).
   - If `.doctrack/_project.md` exists and `Current phase` is `complete` → ask before re-initializing; if `Current phase` is not `complete` → resume from that phase.
2. **Check `doctrack` CLI:** Run `doctrack --version`. If missing and `cargo` is available, offer `cargo install --git https://github.com/Imminent-Latency/doctrack doctrack` (optional — vault authoring works without it).
3. **Choose where the vault lives:** Ask the person once: a shared vault is `.doctrack/`, committed for everyone (the default); a personal vault lives outside the repo and only they see it. With the CLI, run `doctrack init --mode shared` or `doctrack init --mode personal`, then use the folder `doctrack vault path` prints as the vault root for every step below. A personal vault gets no `.gitignore`, hooks or commits. Without the CLI, only a shared vault is possible.
4. **Create the vault scaffold:**
   - Create `.doctrack/.obsidian/`, `features/`, `components/`, `concepts/`, `decisions/`, `interfaces/`, `guides/`, `references/`.
   - Write `.doctrack/.gitignore` (`doctrack init` writes this one for you):
     ```gitignore
     .obsidian/workspace.json
     .obsidian/workspace-mobile.json
     .obsidian/appearance.json
     .obsidian/hotkeys.json
     .obsidian/app.json
     .obsidian/graph.json
     .cache/
     ```
   - After the first notes exist, run `doctrack migrate --vault-only` once. It writes `.doctrack/_views.base`, the default Bases views (Bases is an Obsidian core plugin), and fills any missing `aliases` and `summary` properties. It also runs `doctrack obsidian`, which writes the map canvas, folder overviews, a folder color snippet and a bookmarks group. Commit `.obsidian/bookmarks.json` and `.obsidian/snippets/`; graph colors and the snippet switch stay in the personal files above, so each person runs `doctrack obsidian` once after cloning.
5. **Detect monorepo indicators:**
   - JS/TS (`workspaces` in `package.json`, `pnpm-workspace.yaml`, `turbo.json`, `nx.json`), Rust (`[workspace]` in `Cargo.toml`), Java/Kotlin (`<modules>` in `pom.xml`, `settings.gradle*`), Go (multiple `go.mod`), `.gitmodules`, or `packages/`/`apps/`/`services/` sub-projects.

## Phase 1: Lightweight Discovery

Read build configs and directory structure only (do not read all source files yet):

1. Identify modules/packages and sort by dependency order (foundations first).
2. Link pre-existing docs (`README.md`, `docs/`, `adr/`, specs) from `references/`: one short note per doc with `original_path:` and `files:` frontmatter, a one-line `summary`, and the doc's path. Don't copy the doc's text into the vault, since copies drift from the original. (Skip root agent instruction files `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`.)
3. Write initial `.doctrack/_project.md` with an `Init Progress` checkpoint table (`Current phase: **phase-1**`, modules table with `pending` status, Phase 3 checklist).

## Phase 2: Deep-Dive Modules (Depth-First, Write-As-You-Go)

Process modules one at a time (or 2–3 independent modules in parallel via subagents):

1. Read source files in small batches (5–10 files).
2. Write `features/{module}.md` as soon as the module's purpose and architecture are clear (patch later if needed).
3. Write each `components/{module}/{component}.md` immediately as you identify each unit — never batch writes until the end.
   - Expected components: 1–2 files → 0; 3–10 files → 2–5; 10–30 files → 5–15; 30–100 files → 15–30; 100+ files → 30+.
4. Include all three `doctrack/` tags (`type`, `status`, `audience/agent`) directly in YAML frontmatter.
5. Checkpoint `_project.md`: mark module `done` with component count and append individual source files to `## File Registry`.

## Phase 3: Cross-Cutting Knowledge Graph & Project Wiring

Update `Current phase` to `phase-3` in `_project.md`:

1. **Concepts (`concepts/`):** Document patterns spanning 2+ modules (target ~N/3 to N/2 concepts).
2. **Decisions (`decisions/`):** Record key technology/design choices and rejected alternatives (target ~N/3 decisions).
3. **Interfaces (`interfaces/`):** Document inter-module APIs, shared schemas, and trait/CLI boundaries.
4. **Guides (`guides/`):** Write procedural `development.md` / `testing.md` / `deployment.md` (`doctrack/audience/human`).
5. **Project instruction files (`AGENTS.md` + `CLAUDE.md`):**
   - Wrap the Doctrack section in `<!-- doctrack:start -->` and `<!-- doctrack:end -->` markers inside canonical **`AGENTS.md`** (keeping total `AGENTS.md` concise).
   - If `CLAUDE.md` does not exist, create a 1-line `CLAUDE.md` containing `@AGENTS.md`. If both already exist, run `doctrack migrate` collision-safe logic or prepend `@AGENTS.md` without overwriting custom rules.
6. **Optional hooks:** Run `doctrack setup-hooks auto` (or target `claude`, `gemini`, `cursor`, `codex`, `copilot`, `git`) to install coverage + note validation hooks.

## Phase 4: Verify Completeness

Update `Current phase` to `phase-4` in `_project.md`, then run:

1. `doctrack validate --all --strict` — fix any broken file refs, broken wikilinks, missing/stray tags, or Mermaid issues.
2. `doctrack coverage` and `doctrack refresh` — confirm 0 undocumented code files and `"All documentation is up to date."`
3. Check graph density (0 orphan notes, strong cross-type links between features, concepts, decisions, and interfaces).
4. `doctrack obsidian` — refresh the map canvas and folder overviews so they include every note.
5. Set `Current phase: **complete**` in `_project.md`.

## Monorepo Layout

For large multi-package repos, nest per-package notes under `.doctrack/packages/{name}/` (`_package.md`, `features/`, `components/`, `concepts/`, `decisions/`, `interfaces/`) with monorepo-wide `concepts/`, `decisions/`, `interfaces/` at `.doctrack/` root and `doctrack/package/{name}` tags. Smaller Cargo/JS workspaces may keep a flat layout if clearly documented in `_project.md`.
