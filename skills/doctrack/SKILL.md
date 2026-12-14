---
name: doctrack
description: >
  Maintains persistent codebase knowledge across sessions as a structured Obsidian
  vault (.doctrack/) paired with the doctrack CLI index. Use proactively after
  meaningful code changes, at session start to orient from existing architecture
  and decisions, or when asked to "doctrack init", "doctrack refresh", "doctrack
  migrate", "sync docs", or "document this project".
license: MIT
compatibility: >
  Works with any coding agent that can read/write files. Optional doctrack and
  doctrack-lsp binaries add tree-sitter code-to-doc indexing and validation.
metadata:
  version: "4.3.0"
  author: liamstar97
---

# Doctrack — Codebase Knowledge Graph

Doctrack maintains a local **knowledge graph** in `.doctrack/` (a standard Obsidian vault committed to git) as persistent memory across sessions, harnesses, and team members. Use native file tools to read and write notes directly, and the `doctrack` CLI for tree-sitter code↔doc indexing, validation, backlinks, and safe note moves.

**Vault location:** A shared vault is `.doctrack/` in the repo. A personal vault lives outside the repo, for one person, and nothing in the repo points at it. `doctrack vault path` prints the vault folder and exits 1 when there is none. Everywhere this skill says `.doctrack/`, use that folder. In a personal vault, never stage or commit vault files.

## Knowledge Graph Structure

| Node | Path | Purpose | Audience |
|------|------|---------|----------|
| **Index** | `_project.md` | Project overview, module map, file registry | Agent |
| **Features** | `features/{name}.md` | What the system does (high-level units) | Agent |
| **Components** | `components/{feature}/{name}.md` | How pieces work internally (dense details) | Agent |
| **Concepts** | `concepts/{name}.md` | Cross-cutting patterns across features | Agent + Human |
| **Decisions** | `decisions/{name}.md` | Why choices were made + rejected alternatives | Agent + Human |
| **Interfaces** | `interfaces/{name}.md` | Contracts and boundaries between modules | Agent + Human |
| **Guides** | `guides/{name}.md` | Procedural workflows only (setup, build, test) | Human |
| **Specs** | `specs/{name}.md` | Machine-readable specs (OpenAPI, schemas) | Agent |
| **References** | `references/{name}.md` | Links to pre-existing repo docs (not copies) | Agent |

`doctrack obsidian` also writes browsing aids for people, which you never edit by hand: `_map.canvas` (an architecture map of features in dependency layers plus compact cross-cutting directory cards), per-feature `components/{feature}/_map.canvas` component drill-down maps (for features with two or more components), an `_overview.md` landing note per folder (frontmatter `type: overview`, `generated: true` with a `generated_hash`, tag `doctrack/type/overview`), a `doctrack` CSS snippet that colors folders by note type, and a Doctrack bookmarks group. A `_overview.md` or sub-canvas you write yourself, without the generated marker, is left alone.

**Rules for every note:**
- **Wikilinks are edges:** Connect related notes with `[[path|Display]]` syntax. Inside a table, escape the pipe: `[[path\|Display]]`, or the link splits across two cells. Avoid orphan notes. Put structural relationships in quoted link properties (`feature: "[[features/auth]]"`, `depends_on`, `used_by`, `implements`) and give each note an `aliases` title and a one-line `summary`, as in [references/templates.md](references/templates.md) "Properties and Links". Obsidian's graph, backlinks and the Bases views in `_views.base` read those properties.
- **Mermaid for all diagrams:** Never use ASCII art. Use `class A,B internal-link;` with node labels matching note paths or titles for clickable graph links (`doctrack validate` warns about ones that match no note). **Never** put `[[wikilinks]]` or `#hex` colors (`#e1f5fe`) inside Mermaid code fences (Obsidian turns `#hex` into spurious tags).
- **Controlled `doctrack/` tag taxonomy:** Every note carries three frontmatter tags:
  - `doctrack/type/{index|feature|component|concept|decision|interface|guide|spec|reference}`
  - `doctrack/status/{active|accepted|rejected|superseded|deprecated|draft}`
  - `doctrack/audience/{agent|human}` *(legacy `doctrack/audience/claude` is accepted in unmigrated vaults)*. Audience says who reads a note. A note that a script or tool writes also gets `generated: true`, as in [references/templates.md](references/templates.md) "Properties and Links".
  - Optional: `doctrack/project/{name}`, `doctrack/package/{name}`. Never invent domain-specific tags.
- **Shape notes so a person can skim them:** open with a `> [!abstract] At a glance` callout of one to three sentences, keep sections short, use tables for anything with a repeated shape (files, symbols, options, settings), keep each bullet under 60 words and each list under 16 items, and put long detail in a collapsed `> [!info]- Details` callout. `doctrack validate` warns about longer bullets and lists (LONG BULLET, LONG LIST). See [references/templates.md](references/templates.md) "Note Shape for People".
- **Accurate file references:** Put full project-relative paths in YAML `files:` and the File Registry table (`references/file-registry.md`, or `_project.md` in small projects). Keep illustrative/non-existent example filenames inside fenced code blocks (not inline backticks in prose, which the indexer treats as real file references).

## When to Use Doctrack

- **At session start:** Read `.doctrack/_project.md` and relevant feature/decision notes before planning changes.
- **Before editing code:** Check existing architecture and contracts (`doctrack docs <file>`).
- **After modifying code:** Update impacted notes (`doctrack impact <file>`), bump `last_updated` (UTC `YYYY-MM-DD`), and validate (`doctrack validate`).
- **On user request:** `"doctrack init"`, `"doctrack refresh"`, `"doctrack migrate"`, `"sync docs"`, `"update docs"`.
- **Skip for:** Trivial formatting edits, comment-only tweaks, or read-only exploration.

## Session Start Workflow

Runs at session start when `.doctrack/` exists or `doctrack vault path` succeeds (idempotent):

1. **Check init state:** Read `_project.md` in the vault folder.
   - If `.doctrack/` exists without `_project.md`, or `Current phase` is not `complete`, tell the user init was interrupted and offer to resume from [references/init-workflow.md](references/init-workflow.md).
2. **Check schema version & legacy setup:**
   - `doctrack coverage` automatically surfaces migration notices, or run `doctrack migrate --check` explicitly (`doctrack_version` < `4.1.0`, legacy `.mcp.json`, `doctrack-mcp` hooks, or `doctrack/audience/claude`). If migration is needed, inform the user and offer `doctrack migrate --dry-run` (or `doctrack migrate --harness-only` when active pre-v4 branches exist).
3. **Verify `doctrack` CLI (optional but recommended):**
   ```bash
   doctrack --version 2>/dev/null
   ```
   - If missing, offer single-command install: `npx github:Imminent-Latency/doctrack` (or `curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh`; fallback: `cargo install --git https://github.com/Imminent-Latency/doctrack doctrack`).
   - If unavailable, proceed using native file read/write tools.
4. **Orient:** Run `doctrack coverage` (or `doctrack refresh` if code changed recently) and read only the notes relevant to the current task.
   - If `doctrack coverage` reports an **Update available** or **Skill outdated** notice, inform the user and offer to run the upgrade flow (`doctrack update` → `doctrack install-skill` (or `--global`) → `doctrack migrate --check` / `doctrack migrate` → `doctrack validate --all --strict`).

## Updating Documentation After Code Changes

1. **Before editing:** Run `doctrack docs <file>` (or `doctrack search <query>`) and read the linked feature, component, concept, and decision notes.
2. **After editing:** Run `doctrack impact <file>` to list vault notes referencing that file or its symbols. A new file lists none, because no note covers it yet.
   - **New module:** write a component note under `components/<feature>/` that lists its files in `files:`, then add File Registry rows. Never add a registry row for a component or feature that has no note: `doctrack validate` flags it.
3. **Edit notes directly:** Update changed architecture, symbols, interfaces, or File Registry entries, writing a Key Symbols entry as `` `name` in `path` `` (or a table row with the name and the path) when another file defines the same name, and set `last_updated` to today's UTC date. Write the prose by the numbered rules in [references/writing.md](references/writing.md); load it only when writing or updating notes. When you edit an existing note for any reason, also bring that note's prose in line with the rules, keeping its meaning, `[[wikilinks]]`, file references and frontmatter intact.
4. **Record choices:** Create a note in `decisions/` for non-trivial choices or rejected alternatives.
5. **Rename safely:** Use `doctrack mv <old> <new>` instead of bare filesystem renames so all incoming `[[wikilinks]]` update automatically with `#anchor` and `|alias` preserved.
6. **Refresh the map:** After adding, renaming or deleting notes, or changing their `feature`, `depends_on`, `used_by` or `summary` properties, run `doctrack obsidian` so the map canvas and folder overviews match. `doctrack obsidian --check` exits 1 when they are out of date.
7. **Validate:** Run `doctrack validate <note>` (or `doctrack validate --all`) to verify file refs, wikilinks, tags, Mermaid hygiene, and that every File Registry row names a note that exists.
8. **Check coverage:** `doctrack coverage` lists files no note names by path. "Named only by a symbol" means a note mentions a name the file defines but never names the file, so treat those as undocumented too.

## Refresh Workflow (`doctrack refresh`)

When asked to refresh or sync docs:

1. Run `doctrack refresh` (or `doctrack refresh --json`) to get a prioritized plan (HIGH → MEDIUM → LOW) of stale timestamps, missing symbols, broken refs/wikilinks, undocumented files, and un-imported docs.
2. Work through stale notes in priority order: read the note and changed source files, patch the note, update `last_updated`, and run `doctrack validate <note>`.
3. Document any newly added code files as component/feature notes and register them in `_project.md`.
4. Re-run `doctrack refresh` until it reports `"All documentation is up to date. No refresh needed."`
5. If refresh ends with "A reconcile pass is recommended", tell the user that line and what `doctrack reconcile plan` estimates. Don't start a pass, run `doctrack reconcile apply`, or work through the plan's batches unless the user asks for it. A pass reads every note in scope and the code behind it, which costs a lot of agent time on a big vault.

## Reconcile Pass (`doctrack reconcile`)

Run only when the user asks for a pass. Follow [references/reconcile.md](references/reconcile.md): mechanical fixes first, then one batch at a time with `doctrack reconcile next` and `doctrack reconcile done <batch>`, one commit per batch, a reason for every fact removed with `--removed`, and `doctrack reconcile report` as the PR description.

## Rewrite Notes for Style (optional, one-time)

Run only when the user asks (`doctrack migrate` may suggest it for notes older than the writing rules). `doctrack migrate` never rewrites prose itself.

1. Work on a new branch and load [references/writing.md](references/writing.md).
2. Rewrite each note's prose by the rules. Keep meaning, frontmatter (except `last_updated`, set to today's UTC date), headings, `[[wikilinks]]`, file references, Mermaid and code unchanged.
3. Run `doctrack validate --all --strict`, then deliver the whole pass as one reviewable change (a single PR or diff) for the user to approve.

## Merging Branches & Resolving Vault Conflicts

- **Before merging an outdated branch:** Run `doctrack migrate` on the branch first (deterministic hunks auto-merge cleanly with `main`), or enable the semantic `.doctrack/` merge driver (`doctrack setup-hooks git`).
- **Resolving divergent `.doctrack/` prose conflicts:** Resolve code conflicts first so the source tree is final, settle each `OPEN CONFLICT` block against the merged code with `doctrack resolve`, then run `doctrack validate --all --strict` and `doctrack refresh`. Follow [references/resolve.md](references/resolve.md), which also covers going through conflicts with a person one at a time.

## `doctrack` CLI Reference

All query/mutation commands support `--json` and `--root <DIR>` (default: `DOCTRACK_ROOT` or CWD):

| Command | Speed | Purpose |
|---------|-------|---------|
| `doctrack init [--mode shared\|personal]` | Instant | Create an empty vault: `shared` (default) is `.doctrack/` with git hooks and the merge driver; `personal` is a folder outside the repo. Asks when run in a terminal without `--mode` |
| `doctrack mode [shared\|personal] [--keep-shared]` | Fast vault-only | Show or switch the vault mode. Copies every file, checks the copy, stages the change and never commits. Going personal keeps the shared vault when other people have committed to it, or with `--keep-shared` |
| `doctrack vault path` | Instant | Print the vault folder; exits 1 when there is none |
| `doctrack coverage` | Full index (cached) | Vault note count, code files, verified/fuzzy links, undocumented files |
| `doctrack validate [NOTE \| --all] [--strict]` | Full index (cached) | Validate file refs, line bounds, wikilinks, tags, Mermaid blocks, and `` `name` in `path` `` pairs whose name is gone or moved; `--strict` also shows hints, such as a Key Symbols name that several files define |
| `doctrack impact <FILE>` | Full index (cached) | Notes affected by edits to `<FILE>` |
| `doctrack docs <FILE>` | Full index (cached) | Notes documenting `<FILE>` (separates verified vs fuzzy hints) |
| `doctrack nav [NOTE \| FILE]` | Full index (cached) | Where a note's code references point, or which notes point at a file's symbols; with no path, vault counts. Rewrites `.cache/nav-v1.json`, which editors read |
| `doctrack resolve <SYMBOL>` | Full index (cached) | Source file + line span for `<SYMBOL>` and which notes document it |
| `doctrack resolve --list \| --apply ID \| --defer ID \| --flag ID \| --auto \| --check` | Fast vault-only | Work the merge conflict queue: list blocks with `path:line` links, apply a side or merged text (refused if a fact is lost unless named with `--drop` and `--reason`), defer, flag, settle what the code decides, or run the coverage check on four files |
| `doctrack stale` | Fast vault-only | List all broken file/line refs and broken/ambiguous wikilinks. Refs that are globs or placeholders, gitignored paths, or in a superseded note are not counted as stale |
| `doctrack refresh` | Full index (cached) | Prioritized refresh plan (mtime drift, missing symbols, undocumented files); ends with a reconcile recommendation when one applies |
| `doctrack reconcile plan [--full] [--paths P...]` | Full index (cached) | Check notes against the note rules and the code; writes batches, worst first, to `.cache/reconcile-plan.json` with a token estimate. Run only when the user asks for a pass |
| `doctrack reconcile apply --mechanical [--dry-run]` | Fast vault-only | Fix what needs no agent: properties, table links, retired tags, generated hashes, `doctrack_version`, broken links with one target |
| `doctrack reconcile next [--yes]` | Full index (cached) | Hand out the next batch with its findings, rule text and code diffs, after drafting At a glance boxes and dropping deleted files. The first batch needs `--yes`; resumes a batch already handed out |
| `doctrack reconcile done <BATCH> [--removed FACT REASON]... [--allow-findings]` | Full index (cached) | Check the batch: no fact lost without a reason, no `TODO(doctrack)`, no validate error, no open finding, every new file has a note. Records it in the log |
| `doctrack reconcile score \| report \| facts --before DIR` | Full index (cached) | The quality score out of 100; the PR description for the pass; facts a saved copy of the vault holds that the vault lost |
| `doctrack reconcile signal` | Full index (cached) | Whether a pass is worth it: share of notes failing shape checks, notes whose code moved on, rules new since `doctrack.toml` |
| `doctrack search <QUERY>` | Full index (cached) | Fuzzy search across note titles, summaries, tags, body lines, and symbols |
| `doctrack mv <OLD> <NEW> [--dry-run]` | Fast vault-only | Move/rename a note and rewrite all incoming `[[wikilinks]]` |
| `doctrack backlinks <NOTE>` | Fast vault-only | List every note linking to `<NOTE>` |
| `doctrack obsidian [--check\|--dry-run]` | Fast vault-only | Write the map canvas, folder overview notes, folder colors, graph colors and bookmarks for people browsing in Obsidian; `--check` exits 1 when any is out of date |
| `doctrack setup-hooks [TARGET] [--install-script]` | Instant | Install hooks for `auto\|claude\|gemini\|cursor\|codex\|copilot\|git` (skip silently without doctrack); `--install-script` adds a session-start installer |
| `doctrack migrate [--check\|--dry-run] [--harness-only\|--vault-only]` | Fast vault-only | Check/apply v2/v3 → v4 upgrades (`AGENTS.md`, `doctrack/audience/agent`, hooks, `.mcp.json`) |
| `doctrack merge-driver <BASE> <OURS> <THEIRS> [PATH]` | Instant | Git merge driver for `.doctrack/`: merges fields, sections and rows, and keeps both versions in a conflict block plus a `.doctrack/.conflicts/` ledger entry instead of git markers |
| `doctrack cache [status \| clear]` | Instant | Inspect or clear the `.doctrack/.cache/` symbol cache |
| `doctrack install-skill [-g\|--global]` | Instant | Install the embedded doctrack Agent Skill into `.agents/skills/doctrack/` and link `.claude/skills/doctrack` to it |
| `doctrack update [--check] [--no-lsp] [--from-source]` | Network | Check for or install `doctrack` and `doctrack-lsp` updates from GitHub Releases |

Parsed tree-sitter symbols are cached atomically in `.doctrack/.cache/symbols-v1.json` (gitignored) keyed by file `(mtime, size)` so warm CLI and `doctrack-lsp` runs skip unchanged files.

## Naming Conventions

- **Features / Components / Interfaces:** `kebab-case.md` (`user-authentication.md`, `token-validator.md`)
- **Concepts:** descriptive `kebab-case.md` (`tiered-confidence-matching.md`)
- **Decisions:** verb-prefixed `kebab-case.md` (`chose-postgres.md`, `unfreeze-standalone-doctrack.md`)

## Detailed References (Load On Demand)

- **Note templates & Mermaid/path rules:** [references/templates.md](references/templates.md)
- **Resumable 4-phase init & monorepos (`doctrack init`):** [references/init-workflow.md](references/init-workflow.md)
- **Version history & v1/v2/v3 → v4 migration:** [references/migrations.md](references/migrations.md)
- **Cross-harness install, `AGENTS.md`, hooks & LSP:** [references/harness-integration.md](references/harness-integration.md)
- **Writing rules for note prose (load when writing or updating notes):** [references/writing.md](references/writing.md)
- **Reconcile pass, batch by batch (only when the user asks for one):** [references/reconcile.md](references/reconcile.md)
