---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/mv.rs
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
depends_on:
  - "[[components/dt-cli/commands|CLI Commands]]"
  - "[[components/dt-index/index-store|Index Store]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Note Mover"
summary: "Safely moves or renames a .doctrack/ markdown note (move_note) and rewrites every incoming wikilink across the vault while preserving #heading/#^block anchors and |alias text and leaving..."
---
# Note Mover

## Responsibility

Safely moves or renames a `.doctrack/` markdown note (`move_note`) and rewrites every incoming `[[wikilink]]` across the vault while preserving `#heading`/`#^block` anchors and `|alias` text and leaving fenced/inline code untouched.

## Internal Logic

`move_note` normalizes source and destination paths with `resolve_note_path`, builds a vault-only `Index`, and scans every other note using `rewrite_wikilinks_in_markdown`. For each `[[...]]` token outside fenced blocks and inline backticks, it resolves the target via `Index::resolve_wikilink`; if it points to the moved note, `replace_wikilink_target` swaps the path while preserving `#anchor` and `|alias`. Unless `--dry-run` is set, it creates parent directories, renames the file, and writes updated referring notes.

```mermaid
flowchart TD
    Move[move_note] --> Build[build_vault_only]
    Build --> Scan[Scan notes]
    Scan --> Rewrite[rewrite_wikilinks_in_markdown]
    Rewrite -->|matches old_path| Replace[replace_wikilink_target]
    Replace --> Commit{dry_run?}
    Commit -->|no| Apply[rename + write backlinks]
    Commit -->|yes| Report[MoveReport]
```

## Key Symbols

- `move_note`, `MoveReport`, `UpdatedBacklinkFile`, `format_move`.
- Internal helpers: `replace_wikilink_target`, `rewrite_wikilinks_in_markdown`.

## Relationships

- **Parent feature**: [[features/dt-cli|dt-cli]]
- **Called by**: [[components/dt-cli/cli-entrypoint|CLI Entrypoint]]
- **Uses**: [[components/dt-cli/commands|CLI Commands]], [[components/dt-index/index-store|Index Store]]
- **Interfaces**: [[interfaces/cli-surface|CLI Surface]]
