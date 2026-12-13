---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/update_check.rs
last_updated: "2026-12-11"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
  - "[[components/dt-cli/commands|CLI Commands]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
related:
  - "[[components/dt-cli/install-skill|Skill Installer and Release Distribution]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
aliases:
  - "Release Update Checker and Skill Drift Detection"
summary: "Provides non-blocking GitHub Release update notifications (check_for_update_cached in doctrack coverage, check_for_update_now for doctrack update --check) and Agent Skill version-drift detection..."
---
# Release Update Checker and Skill Drift Detection

## Responsibility

Provides non-blocking GitHub Release update notifications (`check_for_update_cached` in `doctrack coverage`, `check_for_update_now` for `doctrack update --check`) and Agent Skill version-drift detection (`check_skill_version_drift`) in `crates/dt-cli/src/update_check.rs`, presenting agents with the exact multi-step upgrade flow.

## Internal Logic

`check_for_update_cached` caches the latest tag from `DEFAULT_RELEASE_BASE_URL` (overridable via `DOCTRACK_RELEASE_BASE_URL`) inside user cache state (`update-check.json`, resolved by `cache_file_path` via `DOCTRACK_UPDATE_CHECK_CACHE` or `XDG_CACHE_HOME` rather than inside `.doctrack/`) using atomic `write_cache_atomic`. Successful checks use a 24-hour TTL (`UPDATE_CHECK_TTL_SECS`), offline failures back off for 1 hour (`UPDATE_CHECK_ERROR_BACKOFF_SECS`), `fetch_latest_version_fast` caps `curl` at 2s, and `is_update_check_disabled` suppresses background checks when `DOCTRACK_NO_UPDATE_CHECK` or `CI` is set. `record_installed_version` clears update banners right after `doctrack update`. `check_skill_version_drift` reads project-local or global `SKILL.md` frontmatter via `extract_skill_version` and compares numeric semver tuples (`parse_semver`, `is_newer_version`).

```mermaid
flowchart TD
    Cov[doctrack coverage] --> Opt{CI or NO_UPDATE_CHECK?}
    Opt -->|yes| Skip[Skip network check]
    Opt -->|no| TTL{Cache fresh 24h?}
    TTL -->|yes| Cmp[Compare semver]
    TTL -->|no| Curl[fetch_latest_version_fast 2s timeout]
    Curl -->|ok| Save[write_cache_atomic] --> Cmp
    Curl -->|err| Backoff[Record 1h error backoff]
    Cmp -->|newer| Flow[Emit UpdateNotice + build_recommended_flow]
```

## Key Symbols

- Constants & structs: `UPDATE_CHECK_TTL_SECS`, `UPDATE_CHECK_ERROR_BACKOFF_SECS`, `DEFAULT_RELEASE_BASE_URL`, `UpdateCheckCache`, `UpdateNotice`, `UpdateCheckReport`, `SkillDriftNotice`.
- Version & env helpers: `is_truthy_env`, `now_unix_secs`, `home_dir`, `parse_semver`, `is_newer_version`, `is_update_check_disabled`, `release_base_url`, `cache_file_path`, `detect_skill_install_cmd`, `build_recommended_flow`.
- Network & cache: `fetch_latest_version_fast`, `extract_version_from_tag_url`, `read_cache`, `write_cache_atomic`, `record_installed_version`, `check_for_update_with_fetcher`, `check_for_update_cached`, `check_for_update_now`, `format_update_check`.
- Skill drift: `extract_skill_version`, `check_skill_version_drift`.
- Unit tests (`tests`): `semver_comparison_handles_v_prefix_and_ordering`, `extract_skill_version_parses_metadata_version`, `cached_update_check_honors_ttl_without_network`.

## Relationships

- **Parent feature**: [[features/dt-cli|dt-cli]]
- **Called by**: [[components/dt-cli/cli-entrypoint|CLI Entrypoint]], [[components/dt-cli/commands|CLI Commands]]
- **Works with**: [[components/dt-cli/install-skill|Skill Installer and Release Distribution]], [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]
- **Interfaces**: [[interfaces/cli-surface|CLI Surface]]
