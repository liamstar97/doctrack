---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/commands.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
depends_on:
  - "[[components/dt-index/index-store|Index Store]]"
  - "[[components/dt-index/vault-validator|Vault Validator]]"
  - "[[components/dt-index/symbol-cache|Symbol Cache]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
  - "[[interfaces/dt-index-api|dt-index API]]"
aliases:
  - "CLI Commands"
summary: "Implements all read-only query, validation, search, refresh-planning, and self-update subcommands (coverage, validate, impact, docs_for_file, resolve_symbol, stale, refresh, search, backlinks, run_update) along with their JSON-serializable report structs and text formatters."
---
# CLI Commands

## Responsibility

Implements all read-only query, validation, search, refresh-planning, and self-update subcommands (`coverage`, `validate`, `impact`, `docs_for_file`, `resolve_symbol`, `stale`, `refresh`, `search`, `backlinks`, `run_update`) along with their JSON-serializable report structs and text formatters.

## Internal Logic

Every command finds the vault with `vault_root` from [[components/dt-index/vault-location|Vault Location]], so it works on a personal vault too. `FileWatcher`-free vault commands (`stale`, `backlinks`) call `Index::build_vault_only()` via `resolve_note_path`, while symbol-aware commands (`coverage`, `validate`, `impact`, `docs_for_file`, `resolve_symbol`, `refresh`, `search`) call `Index::build()` (which leverages `.doctrack/.cache/` `symbols-v1.json`). `coverage` also calls `check_migration_notices`, `check_for_update_cached`, and `check_skill_version_drift` to surface legacy layout notices, upgrade steps, and skill drift in `CoverageReport`. A code file counts as documented only when a note names it by path (frontmatter `files:` or an inline path; File Registry rows alone don't count). Files with only symbol matches go in `symbol_only_files`, and `format_coverage` puts both counts and any registry rows that name a missing note into its first line, which the session-start hook prints. `search` scans note metadata *and* every note body line via `multi_token_score` and `truncate_excerpt`. `refresh` first settles merge conflicts the code now decides, through `refresh_conflicts` in [[components/dt-cli/resolve-conflicts|Resolve Conflicts]], so it can write notes, and reports settled, open and escalated conflicts in a "Merge conflicts" section. `validate` builds the full index so it can check `` `name` in `path` `` pairs, and adds ledger warnings (`OpenConflict`, `NeedsDecision`) to the matching notes. `ValidateReport::hint_count` counts hints; `drop_hints` removes them unless `--strict` is given, and `format_validate` prints them as `[hint]`. `refresh` also runs `find_unimported_docs`, skipping root agent instruction files (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Last, it fills `reconcile_recommendation` from `reconcile::signal` in [[components/dt-cli/reconcile|Reconcile]], and `format_refresh` prints that line when a pass is recommended. Refresh only passes the line on. `run_update` prefers SHA256-verified prebuilt archives from GitHub Releases (overridable via `DOCTRACK_RELEASE_BASE_URL` or `--from-source`), atomically replacing binaries outside build target directories, records the installed version via `record_installed_version`, prints `print_post_update_next_steps`, and falls back to `cargo install` when needed.

```mermaid
flowchart TD
    Query[CLI Command] --> Fast{Vault-only?}
    Fast -->|yes| VaultOnly[stale / backlinks]
    Fast -->|no| Full[coverage / validate / impact / docs / resolve / refresh / search]
    Full --> Cache[SymbolCache + dt-index]
    VaultOnly --> Index[dt-index]
```

## Key Symbols

- Report and option structs: `CoverageReport`, `ValidateReport` (`should_fail`), `ImpactEntry`, `ImpactReport`, `DocsForFileReport`, `SymbolLocation`, `ResolveSymbolReport`, `StaleEntry`, `StaleReport`, `RefreshNotePlan`, `RefreshReport`, `SearchHit`, `SearchReport`, `BacklinkHit`, `BacklinksReport`, `CacheStatusReport`, `CacheClearReport`, `UpdateOptions`, `TempDirGuard` (`Drop::drop`).
- Handlers: `coverage`, `validate`, `impact`, `docs_for_file`, `resolve_symbol`, `stale`, `refresh`, `search`, `backlinks`, `cache_status`, `cache_clear`, `run_update`.
- Update helpers: `current_release_target`, `is_cargo_target_dir`, `default_local_bin_dir`, `resolve_update_bin_dir`, `normalize_release_tag`, `expected_sha256_for_archive`, `run_cargo_update`, `resolve_latest_tag_unix`, `curl_download`, `sha256_file_unix`, `atomic_install_unix`, `run_prebuilt_update`, `print_post_update_next_steps`.
- Query/text helpers: `resolve_note_path`, `rel_to_vault`, `rel_to_root`, `find_unimported_docs`, `truncate_excerpt`, `multi_token_score`, `format_bytes`, `format_coverage`, `format_validate`, `format_impact`, `format_docs`, `format_resolve`, `format_stale`, `format_refresh`, `format_search`, `format_backlinks`, `format_cache_status`, `format_cache_clear`.

