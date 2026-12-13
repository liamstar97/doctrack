---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/install_skill.rs
  - scripts/install.mjs
  - install.sh
  - install.ps1
  - package.json
  - .github/workflows/release.yml
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[components/dt-cli/commands|CLI Commands]]"
  - "[[features/doctrack-skill|doctrack-skill]]"
aliases:
  - "Skill Installer and Release Distribution"
summary: "Embeds the skills/doctrack/ Agent Skill directly inside the doctrack binary (install-skill) and pairs it with zero-publish single-command installers (npx github:liamstar97/doctrack, install.sh,..."
---
# Skill Installer and Release Distribution

## Responsibility

Embeds the `skills/doctrack/` Agent Skill directly inside the `doctrack` binary (`install-skill`) and pairs it with zero-publish single-command installers (`npx github:liamstar97/doctrack`, `install.sh`, `install.ps1`) backed by tag-triggered multi-platform GitHub Releases.

## Internal Logic

`crates/dt-cli/src/install_skill.rs` compiles the six `skills/doctrack/` markdown files (including `references/writing.md`) into `EMBEDDED_SKILL_FILES` using `include_str!`. At runtime, `install_skill` resolves `.agents/skills/doctrack/` under the project root (or `~/.agents/skills/doctrack/` when `--global` / `-g` is passed, or a custom `--dir`). Before writing, it checks `symlink_metadata` so repositories with symlinked skill directories are skipped unless `--force` is given.

Because Claude Code loads project skills only from `.claude/skills/` while other harnesses read `.agents/skills/`, `ensure_claude_link` then points `.claude/skills/doctrack` (or `~/.claude/skills/doctrack` for `--global`) at the canonical copy with the relative symlink `CLAUDE_LINK_TARGET` (`../../.agents/skills/doctrack`). It leaves a correct link alone (compared by canonical path, so a `.claude/skills` directory that is itself a link to `.agents/skills` is never removed), keeps a foreign link or a separate copy unless `--force`, links even when the canonical directory is a skipped symlink, and falls back to copying the files where symlinks fail (Windows without Developer Mode). `--no-claude-link` and `--dir` installs skip it; the outcome is reported in `ClaudeLinkReport` (`created`, `already_linked`, `replaced`, `copied`, `skipped`).

Single-command installers (`scripts/install.mjs`, `install.sh`, `install.ps1`) detect OS/architecture (preferring `aarch64-apple-darwin` under Rosetta and falling back to `cargo install` on musl/unsupported targets), resolve the latest release URL redirect without API rate limits (`install.sh` falls back to the newest stable `vX.Y.Z` tag from `git ls-remote --tags --refs` when the redirect is blocked, e.g. by the Claude cloud GitHub proxy), verify archive SHA256 against `checksums.txt`, atomically install `doctrack` and `doctrack-lsp` (`--no-lsp` to skip), and run `doctrack install-skill` by full binary path. `package.json` registers the bin command as `doctrack-installer` so `npx` never shadows the installed `doctrack` CLI.

```mermaid
flowchart TD
    User[Single-command Installer] --> Resolve[Resolve tag redirect]
    Resolve --> Verify[Download archive and verify SHA256]
    Verify --> Extract[Atomic install doctrack and doctrack-lsp]
    Extract --> Skill[Run doctrack install-skill]
    Skill --> Sym{Target is symlink?}
    Sym -->|yes without force| Skip[Skip preserving symlink]
    Sym -->|no or force| Write[Write EMBEDDED_SKILL_FILES]
    Skip --> Link[ensure_claude_link]
    Write --> Link
    Link --> Claude[.claude/skills/doctrack links to .agents/skills/doctrack]
```

## Key Symbols

- `EmbeddedSkillFile`, `EMBEDDED_SKILL_FILES`, `InstallSkillOptions`, `InstallSkillReport`, `install_skill`, `format_install_skill`.
- `CLAUDE_LINK_TARGET`, `ClaudeLinkReport`, `ensure_claude_link`, `format_claude_link` (also called by `setup_hooks` for the Claude target).
- `resolve_home_dir` in `crates/dt-cli/src/install_skill.rs`.
- Tested in `crates/dt-cli/tests/cli_integration.rs` (`install_skill_writes_embedded_files_and_protects_symlinks`, `install_skill_links_claude_skills_to_canonical_copy`, `install_skill_keeps_legacy_copy_unless_forced`, `install_skill_never_deletes_canonical_through_linked_claude_skills_dir`, `install_skill_global_links_home_claude_skills`).

## Relationships

- **Parent feature**: [[features/dt-cli|dt-cli]]
- **Called by**: [[components/dt-cli/cli-entrypoint|CLI Entrypoint]]
- **Works with**: [[components/dt-cli/commands|CLI Commands]], [[features/doctrack-skill|doctrack-skill]]
- **Interfaces**: [[interfaces/cli-surface|CLI Surface]]
