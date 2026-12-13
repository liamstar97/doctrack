---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/merge_driver.rs
  - .doctrack/.gitattributes
last_updated: "2026-12-10"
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
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
aliases:
  - "Semantic Vault Merge Driver"
summary: "Implements doctrack merge-driver in crates/dt-cli/src/merge_driver.rs so Git merges across migrated (v4.0.0) and outdated (v2/v3) branches resolve .doctrack/ YAML frontmatter conflicts..."
---
# Semantic Vault Merge Driver

## Responsibility

Implements `doctrack merge-driver` in `crates/dt-cli/src/merge_driver.rs` so Git merges across migrated (`v4.0.0`) and outdated (`v2`/`v3`) branches resolve `.doctrack/` YAML frontmatter conflicts automatically while running standard 3-way merge on Markdown note bodies.

## Internal Logic

`run_merge_driver` reads `base` (`%O`), `ours` (`%A`), and `theirs` (`%B`), invokes `merge_vault_note_contents`, and writes the merged note back to `ours`. `split_frontmatter` and `parse_yaml_mapping` extract leading YAML mappings; `merge_frontmatter_mappings` resolves `doctrack_version` via `parse_semver_tuple` + `resolve_semver_field` (max semver), `last_updated` via `is_iso_date` + `resolve_date_field` (newest date), `tags` via `normalize_tag` (`doctrack/audience/claude` → `doctrack/audience/agent`) + `merge_string_lists_3way`, sequence fields (`files`, `related_features`, `implementors`, `consumers`) via `resolve_string_list_field` / `try_resolve_any_string_list`, and scalar fields via `resolve_3way_value`. Malformed YAML or conflicting non-set scalars fall back cleanly to `git_merge_file_raw` (`git merge-file -p`), while clean frontmatter pairs with `merge_body_3way` (rendered via `format_frontmatter_yaml` / `format_scalar_str` / `needs_yaml_quotes`).

```mermaid
flowchart TD
    In[Base / Ours / Theirs] --> Split[split_frontmatter]
    Split --> ValidYAML{Valid YAML mappings?}
    ValidYAML -->|no| Raw[git_merge_file_raw fallback]
    ValidYAML -->|yes| FM[merge_frontmatter_mappings]
    FM -->|scalar conflict| Raw
    FM -->|clean| Body[merge_body_3way via git merge-file]
    Body --> Write[Write merged note to ours path]
```

## Key Symbols

- `MergeOutcome`, `TempDirGuard` (`Drop::drop`), `run_merge_driver`, `merge_vault_note_contents`.
- Frontmatter helpers: `split_frontmatter`, `parse_yaml_mapping`, `merge_frontmatter_mappings`, `resolve_3way_value`, `value_as_string`, `parse_semver_tuple`, `resolve_semver_field`, `is_iso_date`, `resolve_date_field`, `normalize_tag`, `extract_string_list`, `resolve_string_list_field`, `try_resolve_any_string_list`, `merge_string_lists_3way`, `format_frontmatter_yaml`, `format_scalar_str`, `needs_yaml_quotes`.
- Body merge: `merge_body_3way`, `git_merge_file_raw`.
- Unit tests (`tests`): `semantic_frontmatter_and_non_overlapping_body_merge_cleanly`, `conflicting_body_keeps_clean_frontmatter_and_marks_only_body`, `conflicting_scalar_frontmatter_falls_back_safely`.

## Relationships

- **Parent feature**: [[features/dt-cli|dt-cli]]
- **Called by**: [[components/dt-cli/cli-entrypoint|CLI Entrypoint]]
- **Configured by**: [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]
- **Interfaces**: [[interfaces/cli-surface|CLI Surface]]
