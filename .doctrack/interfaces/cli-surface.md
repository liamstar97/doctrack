---
type: interface
implementors:
  - dt-cli
consumers:
  - doctrack-skill
last_updated: "2026-12-12"
status: active
tags:
  - doctrack/type/interface
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Interface: CLI Surface"
summary: "The doctrack binary exposes all index, validation, note-movement, hook-setup, and migration workflows as shell subcommands with optional --json and --root <DIR> flags."
---
# Interface: CLI Surface

## Contract

The `doctrack` binary exposes all index, validation, note-movement, hook-setup, and migration workflows as shell subcommands with optional `--json` and `--root <DIR>` flags.

```mermaid
classDiagram
    class DoctrackCli {
        +coverage() CoverageReport
        +validate(note, strict) ValidateReport
        +impact(file) ImpactReport
        +docs(file) DocsForFileReport
        +resolve(symbol) ResolveSymbolReport
        +stale() StaleReport
        +refresh() RefreshReport
        +search(query) SearchReport
        +mv(old, new, dry_run) MoveReport
        +backlinks(note) BacklinksReport
        +setup_hooks(target, opts) SetupHooksReport
        +migrate(dry_run, check, scope, no_claude_shim) MigrateReport
        +merge_driver(base, ours, theirs, path) MergeOutcome
        +cache(status | clear) CacheReport
        +install_skill(global, dir, force) InstallSkillReport
        +update(check, no_lsp, from_source, version, bin_dir) Result
    }
```

## Implementors

- [[features/dt-cli|dt-cli]] — Implemented across [[components/dt-cli/cli-entrypoint|CLI Entrypoint]], [[components/dt-cli/commands|CLI Commands]], [[components/dt-cli/install-skill|Skill Installer and Release Distribution]], [[components/dt-cli/update-check|Release Update Checker and Skill Drift Detection]], [[components/dt-cli/merge-driver|Semantic Vault Merge Driver]], [[components/dt-cli/note-mover|Note Mover]], and [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]], backed by [[interfaces/dt-index-api|dt-index API]].

## Consumers

- [[features/doctrack-skill|doctrack-skill]] — Directs coding agents to run `doctrack docs` before editing, `doctrack impact` after editing, `doctrack mv` for renames, `doctrack validate` after note edits, and `doctrack refresh` for drift checks.

## Validation rules

- `validate` exits `1` on errors (and on warnings when `--strict` is set); unknown subcommands or missing arguments exit `2`.
- `refresh` is idempotent: returns `"All documentation is up to date. No refresh needed."` when clean, and skips `AGENTS.md`/`CLAUDE.md`/`GEMINI.md`.
- Legacy `--coverage`, `--validate-note`, `--check-impact`, `--setup-hooks`, and `--update` flags remain supported as aliases.
