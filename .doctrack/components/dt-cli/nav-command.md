---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/nav.rs
  - crates/dt-cli/tests/nav.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
depends_on:
  - "[[components/dt-index/code-navigation|Code Navigation]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Nav Command"
summary: "`doctrack nav` shows where a note's code references point or which notes point at a file, and the migrate step that adds paths to bare Key Symbols names."
---
# Nav Command

> [!abstract] At a glance
> `doctrack nav` with a note lists each reference and its target. With a code file it lists the file's symbols and the notes that mention them. With no path it prints vault counts and rewrites `nav-v1.json`.

## Output

Lines print 1-based. `--json` returns a `NavReport` tagged by `kind`: `vault`, `note` or `file`. A `.md` path under the vault, or any path inside the vault folder, is read as a note.

## Migrate step

`pair_key_symbols` gives a bare Key Symbols bullet its path, as in `` `name` in `path` ``, when all of these hold:

- The name is the only symbol on the line and opens the bullet.
- The name has no parent and no path yet.
- Exactly one of the note's own files defines it.

Bullets with several names, and tables, are left for a person or agent. `doctrack migrate --vault-only` runs it, and it changes nothing on a second run.

## Key symbols

| Symbol | Role |
| --- | --- |
| `nav` in `crates/dt-cli/src/nav.rs` | Builds the index and picks the report. |
| `format_nav` | The text output. |
| `pair_key_symbols` | The migrate rewrite. |
