---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/build.rs
  - crates/dt-cli/src/lib.rs
  - crates/dt-cli/src/main.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[components/dt-cli/commands|CLI Commands]]"
  - "[[components/dt-cli/install-skill|Skill Installer and Release Distribution]]"
  - "[[components/dt-cli/update-check|Release Update Checker and Skill Drift Detection]]"
  - "[[components/dt-cli/merge-driver|Semantic Vault Merge Driver]]"
  - "[[components/dt-cli/resolve-conflicts|Resolve Conflicts]]"
  - "[[components/dt-cli/note-mover|Note Mover]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
aliases:
  - "CLI Entrypoint"
summary: "Parses global options (--json, --root <DIR>, -V/--version, -h/--help) and subcommands (including legacy --coverage, --validate-note, --check-impact, --setup-hooks, and --update flags), then dispatches to dt_cli modules and formats human or JSON output."
---
# CLI Entrypoint

## Responsibility

Parses global options (`--json`, `--root <DIR>`, `-V/--version`, `-h/--help`) and subcommands (including legacy `--coverage`, `--validate-note`, `--check-impact`, `--setup-hooks`, and `--update` flags), then dispatches to `dt_cli` modules and formats human or JSON output.

## Internal Logic

`main` scans `std::env::args().skip(1)`, extracting `--json` and `--root` regardless of position before matching the positional subcommand. Calling `doctrack` with no arguments prints help and exits `0`; unknown commands or missing arguments invoke `fail_usage` (exit `2`). `emit` serializes any `Serialize` report via `serde_json::to_string_pretty` when `--json` is set, or delegates to the command's text formatter. `resolve` followed by an argument that starts with `--` goes to `run_resolve_conflicts`, which handles `--list`, `--apply`, `--defer`, `--flag`, `--auto` and `--check`. A refused apply, or a check that finds a lost fact, exits `1`. Any other `resolve <SYMBOL>` is still a symbol lookup. `init`, `mode` and `vault path` go to [[components/dt-cli/vault-modes|Vault Modes]]; `ask_mode` prompts for the mode when `init` runs on a terminal without `--mode`. `vault path` exits `1` when the vault folder is missing. `reconcile` goes to `run_reconcile`, which parses `plan`, `apply --mechanical` and `signal` for [[components/dt-cli/reconcile|Reconcile]], and `next`, `done`, `score`, `report` and `facts` for [[components/dt-cli/reconcile-pass|Reconcile Pass]]. `apply` without `--mechanical` is a usage error. `nav` takes zero or one path and goes to [[components/dt-cli/nav-command|Nav Command]]. `validate` drops hints from its report unless `--strict` is given. `next` exits 3 while it waits for `--yes`, and a refused `done` or a `facts` check that finds a lost fact exits 1.

```mermaid
flowchart TD
    Args[main args] --> Flags[Parse --json / --root]
    Flags --> Empty{No command?}
    Empty -->|yes| Help[print_help exit 0]
    Empty -->|no| Match{Subcommand}
    Match -->|valid| Dispatch[Run dt_cli handler]
    Match -->|invalid| Err2[fail_usage exit 2]
    Dispatch --> Emit[emit JSON or text]
```

## Key Symbols

- `main` in `crates/dt-cli/src/main.rs`, `default_project_root`, `version_string`, `emit`, `require_single_arg`, `reject_extra_args`, `fail_usage`, `print_help`.
- `crates/dt-cli/src/lib.rs` re-exports `commands`, `hooks`, `install_skill`, `merge_driver`, `migrate`, `mode`, `mv`, `nav`, `resolve`, `update_check`.
- `crates/dt-cli/build.rs` sets compile-time `GIT_HASH`.

