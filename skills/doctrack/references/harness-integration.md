# Cross-Harness Setup, Hooks & LSP

## Single-Command Install (Binaries + Skill)

Installs `doctrack` + `doctrack-lsp` into `~/.local/bin` and the Agent Skill into `.agents/skills/doctrack/` (project-local, read by Codex, Cursor, Gemini CLI, Copilot, OpenCode, Antigravity, Amp, and Cline), plus a relative symlink `.claude/skills/doctrack` → `../../.agents/skills/doctrack` because Claude Code loads project skills only from `.claude/skills/`:

```bash
# Node.js / npx (no npm account or Rust required)
npx github:Imminent-Latency/doctrack

# POSIX shell (macOS / Linux)
curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh

# Windows PowerShell
irm https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.ps1 | iex
```

Flags:
- `-g` / `--global` (PowerShell: `-Global`): install the skill globally into `~/.agents/skills/doctrack/` (and link `~/.claude/skills/doctrack` to it)
- `--no-lsp` (PowerShell: `-NoLsp`): skip installing `doctrack-lsp`
- `--binaries-only` (PowerShell: `-BinariesOnly`): install binaries only

## Refreshing or Installing the Skill Alone

If `doctrack` is already installed, run:

```bash
doctrack install-skill           # project-local .agents/skills/doctrack/ + .claude/skills/doctrack link
doctrack install-skill --global  # global ~/.agents/skills/doctrack/ + ~/.claude/skills/doctrack link
```

### Skill layout

One canonical copy lives in `.agents/skills/doctrack/`; `.claude/skills/doctrack` is a committed relative symlink to it, so every harness sees the same files and updates touch one place. `install-skill`:

- creates the link when it is missing and leaves a correct link alone;
- leaves a different link or a separate copy (for example a v3 `.claude/skills/doctrack`) in place and says so; `--force` replaces it with the link;
- links even when `.agents/skills/doctrack` is itself a symlink it won't overwrite;
- copies the files instead where symlinks can't be created (Windows without Developer Mode);
- skips the link with `--no-claude-link`, and never links for `--dir` installs.

`setup-hooks claude` (or `auto` with a `.claude/` directory) also creates the link when `.agents/skills/doctrack` exists. Commit both paths; if a `.gitignore` ignores `.claude/` or `.agents/`, un-ignore `.claude/skills/` and `.agents/skills/`.

`npx skills add Imminent-Latency/doctrack` writes only `.agents/skills/doctrack/`; run `doctrack install-skill` afterwards (or create the link yourself) so Claude Code loads the skill.

Or install only the Markdown skill files via `skills.sh`:

```bash
npx skills add Imminent-Latency/doctrack
npx skills add Imminent-Latency/doctrack -g
```

## Installing Binaries via Cargo (Fallback)

```bash
cargo binstall doctrack dt-lsp  # prebuilt via GitHub Releases (if cargo-binstall is installed)
cargo install --git https://github.com/Imminent-Latency/doctrack doctrack dt-lsp  # build from source
```

## `AGENTS.md` + `CLAUDE.md` Pattern

Maintain `AGENTS.md` as the single source of truth (wrapped in `<!-- doctrack:start -->` / `<!-- doctrack:end -->` markers). For Claude Code compatibility across macOS, Linux, and Windows without duplicating rules or relying on Git symlinks, keep a 1-line `CLAUDE.md`:

```markdown
@AGENTS.md
```

## Lifecycle Hooks (`doctrack setup-hooks`)

Run `doctrack setup-hooks auto` (detects existing harness dirs, falling back to `git`) or pick a target explicitly:

| Target | Config Written | Behavior |
|--------|----------------|----------|
| `claude` | `.claude/settings.json` | `SessionStart` (`doctrack coverage`) + `PostToolUse` on `Write\|Edit\|MultiEdit` (`doctrack validate`) |
| `gemini` | `.gemini/settings.json` | `SessionStart` + `AfterTool` on `write_file\|replace` |
| `cursor` | `.cursor/hooks.json` | `afterFileEdit` validating `.doctrack/*.md` edits |
| `codex` | `.codex/hooks.json` | `SessionStart` + `PostToolUse` on `apply_patch\|write_file` |
| `copilot` | `.github/hooks/doctrack.json` | `SessionStart` + `PostToolUse` on `edit\|create` |
| `git` | `.git/hooks/pre-commit`, `pre-merge-commit`, `.doctrack/.gitattributes`, `.git/config` | Refuses staged notes that still hold git conflict markers (this check needs only git and awk, so it runs without doctrack too), stages `.doctrack/.conflicts/` ledger entries on `pre-commit`, runs `doctrack validate --all` on `pre-commit` / `pre-merge-commit`, checks for unmigrated notes on merge, and enables the semantic `doctrack merge-driver` for `.doctrack/*.md` (falling back to `git merge-file` when doctrack is not installed) |

Use `git` hooks alongside any agent harness to catch multi-agent slug drift or broken backlinks before commits land.

### Environments Without doctrack

Every generated hook is gated on `command -v doctrack >/dev/null 2>&1` and exits 0 silently when the binary is missing, so committed hook configs never report errors in fresh cloud sessions, CI, or for contributors who have not installed doctrack.

To have the checks run there too, add `--install-script` (works with any target, including `auto`):

```bash
doctrack setup-hooks claude --install-script
```

This writes `.doctrack/hooks/session-start.sh` and wires the `SessionStart` hook of `claude`, `gemini`, `codex`, and `copilot` to it (Claude Code gets a 300 s hook timeout for the download). The script:

- installs `doctrack` (binaries only, no LSP) via `install.sh` when it is not on `PATH`, pinned to the release that generated the script (`DOCTRACK_VERSION` overrides; re-run `setup-hooks --install-script` after upgrading to refresh the pin), choosing `~/.local/bin` if it is on `PATH`, else a writable `/usr/local/bin`, else `~/.local/bin`;
- appends the install dir to `$CLAUDE_ENV_FILE` (Claude Code) when it was not already on `PATH`;
- runs `doctrack coverage`, keeping install output on stderr so only coverage reaches the agent's context;
- always exits 0.

Commit the script. While it exists, later `setup-hooks` and `migrate` runs keep the session hooks pointed at it; delete it to revert. Environment overrides: `DOCTRACK_SKIP_INSTALL=1`, `DOCTRACK_VERSION=<tag>`, `DOCTRACK_INSTALL_DIR=<dir>`, `DOCTRACK_INSTALL_URL=<url>`.

## Editor Integration (`doctrack-lsp`)

`doctrack-lsp` speaks LSP over stdio: hover, definition and references across code and vault notes, a code lens with note counts on documented symbols, clickable code refs in notes, workspace symbol search over notes, the `doctrack.openNotes` and `doctrack.openInObsidian` commands, and `publishDiagnostics` with the same checks as `doctrack validate`.

Run a terminal index diagnostic dump anytime with:

```bash
doctrack-lsp --check .
```
