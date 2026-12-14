# Doctrack

A codebase knowledge graph for AI coding agents. Doctrack builds and maintains a structured Obsidian vault (`.doctrack/`) that travels with your code in git — serving as persistent memory across sessions, models, and agent harnesses.

## What it does

Doctrack creates a **knowledge graph** in a local Obsidian vault:

- **Features** — What the system does. High-level functional overviews.
- **Components** — How pieces work internally. Dense implementation details.
- **Concepts** — Cross-cutting patterns that span multiple features.
- **Decisions** — Why things are built this way, including rejected alternatives.
- **Interfaces** — Contracts and boundaries between features or packages.
- **Guides** — Procedural docs only: build, deploy, test, setup.

Notes are connected via `[[wikilinks]]` and visualized in Obsidian's graph view. Diagrams use Mermaid for token efficiency.

### Key capabilities

- **Harness & LLM agnostic** — Follows the open [Agent Skills](https://agentskills.io) and `AGENTS.md` standards; works with native file read/write tools and the `doctrack` CLI across Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode, Antigravity, Windsurf, and more
- **Proactive documentation** — Automatically updates docs after code changes
- **Code↔doc index** — Tree-sitter symbol extraction across 8 languages, graded confidence tiers, and an atomic `.doctrack/.cache/` for fast warm CLI and LSP queries
- **Link integrity** — Obsidian-accurate wikilink resolution (`#heading`, `#^block`, stems), `doctrack mv` with automatic backlink rewriting, and schema/Mermaid validation, including diagram nodes that link to no note
- **Obsidian-native notes** — Relationships live in quoted link properties (`feature`, `depends_on`, `used_by`, `implements`) that Obsidian's graph, backlinks and Bases read, plus `aliases`, one-line `summary` properties and ready-made Bases views in `.doctrack/_views.base`
- **Easy to browse** — `doctrack obsidian` writes a map canvas of features, components and decisions, a landing note per folder, colors by note type and a bookmarks group, and `doctrack validate` warns about bullets and lists too long to skim
- **Monorepo support** — Per-package documentation with cross-package concepts and interfaces
- **Decision tracking** — Records why decisions were made AND why alternatives were rejected

## Installation

### Quick Install (One Command — Binaries + Skill)

Installs prebuilt `doctrack` and `doctrack-lsp` binaries into `~/.local/bin` and the Agent Skill into `.agents/skills/doctrack/` (project-local), with `.claude/skills/doctrack` linked to it because Claude Code loads project skills only from `.claude/skills/`:

```bash
# Node.js / npx (no npm account or Rust required)
npx github:Imminent-Latency/doctrack

# macOS / Linux (POSIX sh)
curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh

# Windows (PowerShell)
irm https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.ps1 | iex
```

Pass `-g` / `--global` (PowerShell: `-Global`) to install the skill globally across all projects (`~/.agents/skills/doctrack/`), or `--no-lsp` (PowerShell: `-NoLsp`) to skip `doctrack-lsp`:

```bash
npx github:Imminent-Latency/doctrack -- -g --no-lsp
curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh -s -- -g
```

### Alternative / Partial Installs

- **Refresh or install only the skill (offline, via `doctrack`):**
  ```bash
  doctrack install-skill           # ./.agents/skills/doctrack/ + ./.claude/skills/doctrack link
  doctrack install-skill --global  # ~/.agents/skills/doctrack/ + ~/.claude/skills/doctrack link
  ```
- **Skill only via `skills.sh`** (no binaries; agents use native file tools):
  ```bash
  npx skills add Imminent-Latency/doctrack      # project-local
  npx skills add Imminent-Latency/doctrack -g   # global
  ```
  This writes only `.agents/skills/doctrack/`. Claude Code needs `.claude/skills/doctrack` too: run `doctrack install-skill` afterwards, or `ln -s ../../.agents/skills/doctrack .claude/skills/doctrack`.
- **Prebuilt binaries via [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall) or source build via Cargo:**
  ```bash
  cargo binstall doctrack dt-lsp
  cargo install --git https://github.com/Imminent-Latency/doctrack doctrack dt-lsp
  ```

`doctrack update` upgrades both binaries from GitHub Releases (falling back to `cargo install` if needed).

The skill bundles numbered writing rules for note prose (`skills/doctrack/references/writing.md`, adapted from Cursor's MIT-licensed `unslop` skill). Agents load them only when writing notes and apply them to any note they edit. For older vaults, `doctrack migrate` suggests an optional one-time "Rewrite notes for style" pass that the agent delivers as one reviewable change; migrate never rewrites prose itself.

## The `doctrack` CLI & code↔doc index

`doctrack` maintains a bidirectional index between source symbols (parsed with
tree-sitter and cached in `.doctrack/.cache/`) and vault notes:

| Command | Purpose |
|---------|---------|
| `doctrack init [--mode shared\|personal]` | Create an empty vault: shared (default, `.doctrack/` committed with git hooks) or personal (outside the repo, for you only) |
| `doctrack mode [shared\|personal] [--keep-shared]` | Show or switch the vault mode; copies and checks every file, stages the change, never commits |
| `doctrack vault path` | Print the vault folder |
| `doctrack coverage` | Vault health: notes, links, stale refs, undocumented files |
| `doctrack validate [NOTE \| --all] [--strict]` | Validate file refs, line bounds, wikilinks, tags, Mermaid blocks, and `` `name` in `path` `` pairs |
| `doctrack impact <FILE>` | After changing a file, which notes may need updating |
| `doctrack docs <FILE>` | Which notes document a given source file |
| `doctrack nav [NOTE \| FILE]` | Where a note's code references point, or which notes point at a file's symbols |
| `doctrack resolve <SYMBOL>` | Where a symbol is defined, and what documents it |
| `doctrack stale` | Every broken file reference and broken/ambiguous wikilink |
| `doctrack refresh` | Prioritized plan of documentation that has drifted |
| `doctrack reconcile plan [--full] [--paths P...]` | Check every note in scope against the current note rules and the code; writes batches, worst first, with a token estimate. Opt-in: nothing runs it for you |
| `doctrack reconcile apply --mechanical [--dry-run]` | Make the fixes that need no agent, such as table-link pipes, retired tags and broken links with one target |
| `doctrack reconcile next [--yes]` | Hand an agent the next batch: its findings, the rule text and the code diffs. The first batch needs `--yes` |
| `doctrack reconcile done <BATCH> [--removed FACT REASON]...` | Check a batch before it counts as done: no fact lost without a reason, no placeholder, no open finding |
| `doctrack reconcile score \| report \| facts --before DIR` | The quality score out of 100, the PR description for a pass, and the facts a saved copy holds that the vault lost |
| `doctrack reconcile signal` | Whether a reconcile pass is worth it; `refresh` prints the same line when one is |
| `doctrack search <QUERY>` | Fuzzy search across note titles, summaries, tags, body lines, and symbols |
| `doctrack mv <OLD> <NEW> [--dry-run]` | Move/rename a note and rewrite incoming `[[wikilinks]]` |
| `doctrack backlinks <NOTE>` | List notes whose wikilinks resolve to `<NOTE>` |
| `doctrack obsidian [--check\|--dry-run]` | Write the map canvas, folder overview notes, folder and graph colors, and a bookmarks group for people browsing the vault in Obsidian |
| `doctrack setup-hooks [TARGET] [--install-script]` | Install hooks for `auto\|claude\|gemini\|cursor\|codex\|copilot\|git`; `--install-script` adds a session-start script that installs doctrack when missing |
| `doctrack migrate [--check\|--dry-run] [--harness-only\|--vault-only]` | Check or upgrade v2/v3 repos (`AGENTS.md`, `doctrack/audience/agent`, hooks, `.mcp.json`) |
| `doctrack merge-driver <BASE> <OURS> <THEIRS> [PATH]` | Semantic 3-way YAML frontmatter + body Git merge driver for `.doctrack/*.md` |
| `doctrack cache [status \| clear]` | Inspect or clear the `.doctrack/.cache/` symbol cache |
| `doctrack install-skill [-g\|--global] [--force] [--no-claude-link]` | Install the embedded Agent Skill into `.agents/skills/doctrack/` and link `.claude/skills/doctrack` to it for Claude Code |
| `doctrack update [--check] [--no-lsp] [--from-source]` | Check for or install `doctrack` / `doctrack-lsp` updates from GitHub Releases |

All query and mutation commands support `--json` and `--root <DIR>`.

Links are graded by confidence. `Exact` comes from a file reference that
resolves, `Strong` from a backtick identifier matching a parsed symbol, and
`Fuzzy` from title similarity. Coverage numbers and impact reports count only
the first two — a fuzzy guess is shown as a hint, never as documentation.

Supported languages: Rust, TypeScript, JavaScript, Python, Go, Java, C, C++.

`DOCTRACK_ROOT` overrides the project root (defaults to the working directory).
`DOCTRACK_MAX_INDEXED_FILES` caps how many source files a build will parse.
`DOCTRACK_NO_UPDATE_CHECK=1` (or `CI=1`) disables passive release update notices during `doctrack coverage`.

### Multi-harness hooks & instructions

Doctrack writes project instructions into canonical `AGENTS.md` (with a 1-line
`@AGENTS.md` `CLAUDE.md` shim for Claude Code compatibility) and can install
proactive coverage + note-validation hooks:

```bash
doctrack setup-hooks auto    # detects .claude, .gemini, .cursor, .codex, .github/hooks, or .git
doctrack setup-hooks git     # pre-commit + pre-merge-commit guards + semantic .doctrack/ merge driver
```

Every generated hook first checks `command -v doctrack` and skips silently when
the binary is not on `PATH`, so committed hooks never error for contributors,
CI runners, or fresh cloud agent sessions that do not have doctrack installed.
Without doctrack, the Git merge driver falls back to `git merge-file` (Git's
normal line-based merge).

To make the checks actually run in those environments, add `--install-script`:

```bash
doctrack setup-hooks claude --install-script
```

This writes `.doctrack/hooks/session-start.sh` (commit it) and points the
`SessionStart` hooks of Claude Code, Gemini CLI, Codex, and Copilot at it. The
script installs `doctrack` from GitHub Releases when it is missing, then prints
`doctrack coverage`. It never fails the session: download or install problems
are logged to stderr and it exits 0. Later `setup-hooks` and `migrate` runs keep
using the script while it exists; delete it to go back to plain hooks. Set
`DOCTRACK_SKIP_INSTALL=1` to opt out per environment, or `DOCTRACK_INSTALL_DIR=<dir>`
to choose where it installs. The script installs the doctrack release that
generated it (re-run `setup-hooks --install-script` after upgrading to move the
pin); set `DOCTRACK_VERSION=<tag>` to install a different release.

### Editor integration (`doctrack-lsp`)

`doctrack-lsp` is a language server that surfaces the same index in your editor.
In code, a code lens above a documented symbol counts the notes that name it,
hover lists them, and go-to-definition and find references jump to them. In a
note, code refs are clickable links, hover shows whether each one still
resolves, and diagnostics match `doctrack validate`. Workspace symbol search
finds notes by title or alias, and the `doctrack.openInObsidian` command opens
the notes for the current file in Obsidian. The extensions in
[`editors/vscode`](editors/vscode) (VS Code, Cursor, Antigravity, Windsurf) and
[`editors/zed`](editors/zed) start it for you; neither is published yet. Other
editors can point their LSP client at `doctrack-lsp`. `doctrack-lsp --check .` dumps the whole
index for debugging.

## Getting started

### 1. Initialize your project

Ask your coding agent:

```
> doctrack init
```

During `doctrack init`, your agent will:

1. **Create the vault** — Asks whether the vault is shared (`.doctrack/`, committed for the team) or personal (outside the repo, only for you), then sets it up with Obsidian config
2. **Analyze your codebase** — Reads build configs, maps directory structure, identifies modules
3. **Build the knowledge graph** — Creates feature, component, concept, decision, and interface notes
4. **Wire project instructions** — Updates `AGENTS.md` (and `@AGENTS.md` in `CLAUDE.md`), `README.md`, and procedural guides

A personal vault lives in doctrack's data folder (`~/.local/share/doctrack/vaults/` on Linux, `~/Library/Application Support/doctrack/vaults/` on macOS, `%APPDATA%\doctrack\vaults\` on Windows). `DOCTRACK_VAULT` points doctrack at any other folder, and `DOCTRACK_DATA_DIR` moves the data folder. Switch later with `doctrack mode personal` or `doctrack mode shared`. A personal vault doesn't follow branches.

### 2. Migrating from v2/v3

If an existing repo still uses `CLAUDE.md`, `.mcp.json`, `doctrack-mcp`, or `doctrack/audience/claude`:

```bash
doctrack migrate --dry-run   # preview changes safely (handles AGENTS.md/CLAUDE.md collisions)
doctrack migrate             # apply upgrade and validate vault
```

### 3. Bring an older vault up to the current rules (optional)

A vault written with an older doctrack, or used for a long time, can fall behind the current note rules. `doctrack refresh` says so when a pass is worth it: when over 20% of notes fail the shape checks, the code behind over 15% of notes has moved on, or note rules were added since the vault was last checked. `doctrack.toml` in the vault records which rules that was.

```bash
doctrack reconcile signal             # the numbers behind the recommendation
doctrack reconcile apply --mechanical # fixes that need no agent
doctrack reconcile plan               # batches for an agent, worst first, with a token estimate
```

The plan only lists work. A pass costs agent time, so doctrack never starts one. When you ask an agent for a pass, the doctrack skill has it work one batch at a time:

```bash
doctrack reconcile next --yes         # the first batch, after your yes
doctrack reconcile done b01           # refused while a fact is lost or a finding is open
doctrack reconcile report             # the PR description: scores, batches, facts removed and why
```

Each batch is one commit, so a reviewer can revert one batch and keep the rest.

### 4. Open in Obsidian (optional)

Open `.doctrack/` as a vault in Obsidian to browse the knowledge graph visually. The graph view shows how features, concepts, decisions, and interfaces connect.

## Vault structure

```text
project/
├── .doctrack/                      # Obsidian vault (committed to git)
│   ├── _project.md                 # Project config — read first
│   ├── features/                   # What the system does
│   ├── components/                 # How pieces work internally
│   ├── concepts/                   # Cross-cutting patterns
│   ├── decisions/                  # Why (and why not)
│   ├── interfaces/                 # Contracts between features
│   ├── guides/                     # Procedural docs (build, deploy, test)
│   ├── specs/                      # OpenAPI, schemas
│   └── references/                 # Imported pre-existing docs
├── AGENTS.md                       # Canonical agent orientation
├── CLAUDE.md                       # `@AGENTS.md` compatibility shim
└── README.md
```

### Monorepos

```text
.doctrack/
├── _project.md                     # Package map + cross-package deps
├── packages/
│   └── {name}/
│       ├── _package.md
│       ├── features/ components/ ...
│       └── ...
├── concepts/                       # Monorepo-wide patterns
├── decisions/                      # Monorepo-wide decisions
└── interfaces/                     # Cross-package contracts
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the repository layout and workflow,
and [docs/ANALYSIS.md](docs/ANALYSIS.md) for architecture notes and the
known-issue backlog.

## License

MIT
