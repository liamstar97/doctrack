---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/vault.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-index/doc-matcher|Doc Matcher]]"
  - "[[components/dt-cli/commands|CLI Commands]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
related:
  - "[[concepts/tiered-confidence-matching|Tiered Confidence Matching]]"
  - "[[concepts/knowledge-graph-schema|Knowledge Graph Schema]]"
aliases:
  - "Vault Parser"
summary: "Parses .doctrack/ markdown notes into structured VaultNote records containing YAML Frontmatter, deduplicated FileRef entries, normalized wikilinks (normalize_wikilink_target), inline code identifiers, and UTF-8-safe summaries while ignoring .obsidian, .trash, .git, .smart-env, and .cache."
---
# Vault Parser

## Responsibility

Parses `.doctrack/` markdown notes into structured `VaultNote` records containing YAML `Frontmatter`, deduplicated `FileRef` entries, normalized wikilinks (`normalize_wikilink_target`), inline code identifiers, and UTF-8-safe summaries while ignoring `.obsidian`, `.trash`, `.git`, `.smart-env`, and `.cache`.

## Internal Logic

`parse_vault` walks `.doctrack/` skipping `VAULT_SKIP_DIRS` (checked by `is_vault_internal`) and delegates each markdown file to `parse_note`. `parse_note` splits YAML via `split_frontmatter`, falls back from `fm.title` to `extract_h1` to filename stem, and runs `strip_fenced_blocks` so Mermaid diagrams and fenced examples never manufacture links. `extract_wikilinks` strips `|alias` (and the `\|` form used inside tables), `#heading`/`#^block`, and `.md` via `normalize_wikilink_target`, skipping pure same-note anchor links. `unescaped_table_links` and `escape_table_link_pipes` find and fix table-row links whose bare `|` would split the cell. `generated_body_hash` gives the `sha256:` value that `generated_hash` holds for a `generated: true` note.

```mermaid
flowchart TD
    Parse[parse_note] --> FM[split_frontmatter]
    Parse --> Strip[strip_fenced_blocks]
    Strip --> Refs[extract_file_refs]
    Strip --> Idents[extract_code_idents]
    Parse --> Wiki[extract_wikilinks]
    Wiki --> Norm[normalize_wikilink_target]
    Parse --> Sum[extract_summary]
    Refs --> T1[Frontmatter]
    Refs --> T2[find_table_paths]
    Refs --> T3[find_backtick_paths]
```

## Key Symbols

- `VaultNote` (`property_links`), `Frontmatter` (`aliases`, `summary`, `generated`, `generated_hash`), `bool_like`, `generated_body_hash`, `unescaped_table_links`, `escape_table_link_pipes`, `conflict_marker_lines` (git markers outside fenced code, kept on `VaultNote::conflict_markers`; doctrack conflict blocks are kept on `VaultNote::conflict_blocks` via `parse_conflict_blocks`; `=======` counts only inside an open block, since alone it underlines a heading), `extract_property_links`, `collect_strings`, `string_or_seq`, `NON_LINK_PROPERTIES`, `extract_wikilinks`, `FileRef`, `FileRefSource` (`Frontmatter`, `RegistryTable`, `InlineCode`), `VAULT_SKIP_DIRS` (includes the `.conflicts` ledger folder).
- Extraction helpers: `normalize_wikilink_target`, `backtick_spans`, `CODE_EXTENSIONS`, `looks_like_path`, `looks_like_identifier`, `parse_file_ref`, `strip_code_spans`.
- Code references: `VaultNote::refs` holds every reference with its position, from [[components/dt-index/code-navigation|Code Navigation]]. A path that only completes a `` `name` in `path` `` pair sets `FileRef::paired_only`, and `code_idents` leaves out names that are paired, since the pair already says where they live.
- Boundary-aware matching helpers: `ref_matches_path` (component-suffix comparison) and `mentions_identifier` (ASCII word-boundary scan used by `refresh`).

