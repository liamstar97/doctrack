---
feature: dt-lsp
type: component
files:
  - crates/dt-lsp/src/diagnostics.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# Vault Diagnostics

## Responsibility

Validates a `.doctrack/` vault note on open, save, or filesystem watch events and produces LSP `Diagnostic` items for unresolved file references, out-of-range line numbers, and broken wikilinks.

## Internal Logic

`check_note` looks up the parsed `VaultNote` in `index.vault_notes`, resolves every `file_ref` via `Index::resolve_file_ref` (emitting `DiagnosticSeverity::WARNING` if missing or if `file_ref.line > line_count`), and checks each wikilink against both `{link}.md` on disk and case-insensitive note titles (emitting `DiagnosticSeverity::HINT` if missing). All diagnostics carry `source: "doctrack"`.

```mermaid
flowchart TD
    Check[check_note] --> Refs[resolve_file_ref]
    Refs -->|empty| Warn1[WARNING: Stale reference]
    Refs -->|line > EOF| Warn2[WARNING: Stale line reference]
    Check --> Wiki[Check wikilinks]
    Wiki -->|missing| Hint[HINT: Broken wikilink]
```

## Key Symbols

- `check_note` (`crates/dt-lsp/src/diagnostics.rs`).

## Relationships

- **Parent feature**: [[features/dt-lsp|dt-lsp]]
- **Called by**: [[components/dt-lsp/lsp-server|LSP Server]]
- **Uses**: [[components/dt-index/index-store|Index Store]]
- **Interfaces**: [[interfaces/lsp-protocol-surface|LSP Protocol Surface]]
