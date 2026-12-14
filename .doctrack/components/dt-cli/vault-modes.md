---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/mode.rs
  - crates/dt-cli/tests/vault_modes.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
depends_on:
  - "[[components/dt-index/vault-location|Vault Location]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Vault Modes"
summary: "Runs `doctrack init --mode`, `doctrack mode` and `doctrack vault path`: creates a shared or personal vault and moves it between the two after checking every copied file."
---
# Vault Modes

> [!abstract] At a glance
> `mode.rs` creates a vault in shared or personal mode and switches between them. A switch copies every file, compares SHA-256 hashes, then removes the old copy. It stages changes with git and never commits.

## Commands

```text
doctrack init [--mode shared|personal]
doctrack mode [shared|personal] [--keep-shared]
doctrack vault path
```

`init` without `--mode` asks on a terminal and picks shared otherwise. `mode` with no argument reports the current mode. `vault path` prints the folder and exits 1 when it doesn't exist.

## Init

`init` leaves an existing vault alone. Shared mode creates `.doctrack/` with `VAULT_GITIGNORE` (the Obsidian per-person files and `.cache/`) and calls `hooks::install_shared_git_hooks` in a git repo. Personal mode creates the folder from `personal_vault_dir` and registers it. Both write `doctrack.toml` with the current rules version, see [[components/dt-cli/reconcile|Reconcile]].

## Going personal

`to_personal` copies the vault with `copy_verified`, which skips `.cache/` and `.repo.json` and fails unless both hash maps match. It then registers the new folder. When `--keep-shared` is set, or `other_authors` finds a commit on `.doctrack/` by another email, the shared vault and hooks stay and a warning says the two copies will drift. Otherwise it runs `git rm -r --cached .doctrack`, deletes the folder, calls `hooks::remove_git_hooks` and adds `/.doctrack/` to `.git/info/exclude`.

## Going shared

`to_shared` refuses when `.doctrack/` already exists. It runs `validate` and turns errors into a warning, since the pre-commit hook blocks the commit until they're fixed. It copies with `copy_verified`, unregisters and deletes the personal folder, takes `.doctrack` lines out of `.gitignore` and `.git/info/exclude`, installs hooks and stages `.doctrack/`.

## Refusals

| Case | Result |
|---|---|
| `DOCTRACK_VAULT` is set | `mode` refuses to switch |
| `.doctrack/` exists on `mode shared` | Refuses, since 4.2 can't merge two vaults |
| A copied file's hash differs | Fails before anything is removed |

## Tests

`tests/vault_modes.rs` runs real git repos with `DOCTRACK_DATA_DIR` set to a temp folder through `common::Repo`. It covers the round trip with hash equality, staging, hooks and the exclude file, personal mode never staging vault files, `init` in each mode, keeping a vault other people write to, `--keep-shared`, the `DOCTRACK_VAULT` refusal, `vault path` exit codes, and moving a vault with errors. The eval runs the same round trip on cue2code with `--mode-round-trip`, see [[features/vault-regression-eval|Vault Regression Eval]].

## Key symbols

| Symbol | Role |
|---|---|
| `init`, `InitReport`, `format_init` | `doctrack init` |
| `set_mode`, `current`, `ModeReport`, `format_mode` | `doctrack mode` |
| `vault_path` in `crates/dt-cli/src/mode.rs`, `VaultPathReport`, `format_vault_path` | `doctrack vault path` |
| `copy_verified`, `file_hashes` | Copy and hash check |
| `other_authors` | Finds other people who committed to the shared vault |
