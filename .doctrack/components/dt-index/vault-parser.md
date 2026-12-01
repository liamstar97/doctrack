---
feature: dt-index
type: component
files:
  - crates/dt-index/src/vault.rs
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/claude
---
# Vault Parser

## Responsibility

Parses `.doctrack/` markdown notes into structured `VaultNote` records containing YAML `Frontmatter`, deduplicated `FileRef` entries, wikilinks, inline code identifiers, and UTF-8-safe summaries while ignoring Obsidian internal directories.

## Internal Logic

`parse_vault` walks `.doctrack/` skipping `VAULT_SKIP_DIRS` (`.obsidian`, `.trash`, `.git`, `.smart-env`, checked by `is_vault_internal`) and delegates each markdown file to `parse_note`. `parse_note` splits YAML via `split_frontmatter`, falls back from `fm.title` to `extract_h1` to filename stem, and runs `strip_fenced_blocks` so Mermaid diagrams and fenced examples never manufacture links.

```mermaid
flowchart TD
    Parse[parse_note] --> FM[split_frontmatter]
    Parse --> Strip[strip_fenced_blocks]
    Strip --> Refs[extract_file_refs]
    Strip --> Idents[extract_code_idents]
    Parse --> Wiki[extract_wikilinks]
    Parse --> Sum[extract_summary]
    Refs --> T1[Frontmatter]
    Refs --> T2[find_table_paths]
    Refs --> T3[find_backtick_paths]
```

## Key Symbols

- `VaultNote`, `Frontmatter`, `FileRef`, `FileRefSource` (`Frontmatter`, `RegistryTable`, `InlineCode`).
- Extraction helpers: `backtick_spans`, `CODE_EXTENSIONS`, `looks_like_path`, `looks_like_identifier`, `parse_file_ref`, `strip_code_spans`.
- Boundary-aware matching helpers: `ref_matches_path` (component-suffix comparison) and `mentions_identifier` (ASCII word-boundary scan used by `refresh_docs`).

## Relationships

- **Parent feature**: [[features/dt-index|dt-index]]
- **Used by**: [[components/dt-index/index-store|Index Store]], [[components/dt-index/doc-matcher|Doc Matcher]], [[components/dt-mcp/mcp-tools|MCP Tools]]
- **Concepts**: [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]]
