use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_yaml::Value;

/// How long a successful update-check result is cached (24 hours).
pub const UPDATE_CHECK_TTL_SECS: u64 = 86_400;

/// How long a failed/offline update check backs off before retrying (1 hour).
pub const UPDATE_CHECK_ERROR_BACKOFF_SECS: u64 = 3_600;

/// Default GitHub Releases base URL.
pub const DEFAULT_RELEASE_BASE_URL: &str = "https://github.com/Imminent-Latency/doctrack/releases";

/// On-disk cache payload stored at `~/.cache/doctrack/update-check.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckCache {
    pub checked_at_unix: u64,
    pub latest_version: Option<String>,
}

/// Actionable upgrade notice attached to `CoverageReport` and `UpdateCheckReport`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UpdateNotice {
    pub current_version: String,
    pub latest_version: String,
    pub recommended_flow: Vec<String>,
}

/// Structured output for `doctrack update --check`.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckReport {
    pub current_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    pub update_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<UpdateNotice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Notice emitted when an installed `SKILL.md` is older than the running `doctrack` binary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SkillDriftNotice {
    pub installed_version: String,
    pub cli_version: String,
    pub scope: String,
    pub skill_path: String,
    pub fix_command: String,
}

fn is_truthy_env(name: &str) -> bool {
    std::env::var(name).ok().is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Parse `"v4.0.1"` or `"4.0.1"` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches('v');
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch_raw = parts.next()?;
    let patch_num = patch_raw.split(['-', '+']).next()?;
    let patch = patch_num.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// True when `candidate` is strictly newer than `current` using numeric semver ordering.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// True when passive background update checks are disabled (`DOCTRACK_NO_UPDATE_CHECK` or `CI`).
pub fn is_update_check_disabled() -> bool {
    is_truthy_env("DOCTRACK_NO_UPDATE_CHECK") || is_truthy_env("CI")
}

/// Resolve GitHub Releases base URL (respects `DOCTRACK_RELEASE_BASE_URL` for offline testing).
pub fn release_base_url() -> String {
    std::env::var("DOCTRACK_RELEASE_BASE_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASE_BASE_URL.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// Location of the user-scoped update check cache JSON file.
pub fn cache_file_path() -> Option<PathBuf> {
    if let Some(override_path) =
        std::env::var_os("DOCTRACK_UPDATE_CHECK_CACHE").filter(|v| !v.is_empty())
    {
        return Some(PathBuf::from(override_path));
    }

    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        return Some(
            PathBuf::from(xdg)
                .join("doctrack")
                .join("update-check.json"),
        );
    }

    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return Some(
            PathBuf::from(local)
                .join("doctrack")
                .join("update-check.json"),
        );
    }

    home_dir().map(|h| h.join(".cache").join("doctrack").join("update-check.json"))
}

/// Suggest the exact `install-skill` command matching this repo's setup.
pub fn detect_skill_install_cmd(root: &Path) -> String {
    if root
        .join(".agents")
        .join("skills")
        .join("doctrack")
        .exists()
    {
        return "doctrack install-skill".to_string();
    }
    if !is_update_check_disabled()
        && let Some(home) = home_dir()
        && home
            .join(".agents")
            .join("skills")
            .join("doctrack")
            .exists()
    {
        return "doctrack install-skill --global".to_string();
    }
    "doctrack install-skill (or --global)".to_string()
}

/// Return the ordered CLI commands recommended to upgrade binaries, skill, and vault.
pub fn build_recommended_flow(root: &Path) -> Vec<String> {
    vec![
        "doctrack update".to_string(),
        detect_skill_install_cmd(root),
        "doctrack migrate --check   # if needed: doctrack migrate --dry-run && doctrack migrate"
            .to_string(),
        "doctrack validate --all --strict".to_string(),
    ]
}

#[cfg(unix)]
pub fn fetch_latest_version_fast(base_url: &str) -> Result<String> {
    let latest_url = format!("{}/latest", base_url.trim_end_matches('/'));
    let out = std::process::Command::new("curl")
        .args([
            "-fsSLI",
            "--connect-timeout",
            "1",
            "--max-time",
            "2",
            "-o",
            "/dev/null",
            "-w",
            "%{url_effective}",
            &latest_url,
        ])
        .output()
        .context("running curl for release version check")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("failed to query {latest_url}: {}", stderr.trim());
    }
    let final_url = String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches('/')
        .to_string();
    extract_version_from_tag_url(&final_url)
}

#[cfg(windows)]
pub fn fetch_latest_version_fast(base_url: &str) -> Result<String> {
    let latest_url = format!("{}/latest", base_url.trim_end_matches('/'));
    let script = format!(
        "$r = Invoke-WebRequest -UseBasicParsing -Uri '{latest_url}' -TimeoutSec 2 -MaximumRedirection 5; $r.BaseResponse.ResponseUri.AbsoluteUri"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .context("running PowerShell for release version check")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("failed to query {latest_url}: {}", stderr.trim());
    }
    let final_url = String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches('/')
        .to_string();
    extract_version_from_tag_url(&final_url)
}

fn extract_version_from_tag_url(final_url: &str) -> Result<String> {
    let (_, tag) = final_url
        .rsplit_once("/tag/")
        .filter(|(_, t)| !t.is_empty() && !t.contains('/'))
        .with_context(|| format!("could not extract release tag from URL `{final_url}`"))?;
    let ver = tag.trim().trim_start_matches('v').to_string();
    if parse_semver(&ver).is_none() {
        bail!("unexpected release tag format `{tag}`");
    }
    Ok(ver)
}

fn read_cache(path: &Path) -> Option<UpdateCheckCache> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<UpdateCheckCache>(&raw).ok()
}

fn write_cache_atomic(path: &Path, payload: &UpdateCheckCache) {
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(serialized) = serde_json::to_string_pretty(payload) else {
        return;
    };
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("update-check.json");
    let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
    if fs::write(&tmp, serialized).is_ok() {
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

/// Update the cached latest version immediately after installing binaries so stale
/// update banners disappear right away.
pub fn record_installed_version(version: &str) {
    let Some(path) = cache_file_path() else {
        return;
    };
    let normalized = version.trim().trim_start_matches('v').to_string();
    write_cache_atomic(
        &path,
        &UpdateCheckCache {
            checked_at_unix: now_unix_secs(),
            latest_version: Some(normalized),
        },
    );
}

fn check_for_update_with_fetcher(
    root: &Path,
    cache_path: Option<&Path>,
    current_version: &str,
    disabled: bool,
    now_unix: u64,
    fetch_fn: impl FnOnce() -> Result<String>,
) -> Option<UpdateNotice> {
    if disabled {
        return None;
    }

    if let Some(cp) = cache_path
        && let Some(entry) = read_cache(cp)
    {
        let age = now_unix.saturating_sub(entry.checked_at_unix);
        match entry.latest_version {
            Some(cached_ver) if age < UPDATE_CHECK_TTL_SECS => {
                if is_newer_version(current_version, &cached_ver) {
                    return Some(UpdateNotice {
                        current_version: current_version.to_string(),
                        latest_version: cached_ver,
                        recommended_flow: build_recommended_flow(root),
                    });
                }
                return None;
            }
            None if age < UPDATE_CHECK_ERROR_BACKOFF_SECS => {
                return None;
            }
            _ => {}
        }
    }

    match fetch_fn() {
        Ok(latest) => {
            if let Some(cp) = cache_path {
                write_cache_atomic(
                    cp,
                    &UpdateCheckCache {
                        checked_at_unix: now_unix,
                        latest_version: Some(latest.clone()),
                    },
                );
            }
            if is_newer_version(current_version, &latest) {
                Some(UpdateNotice {
                    current_version: current_version.to_string(),
                    latest_version: latest,
                    recommended_flow: build_recommended_flow(root),
                })
            } else {
                None
            }
        }
        Err(_) => {
            if let Some(cp) = cache_path {
                write_cache_atomic(
                    cp,
                    &UpdateCheckCache {
                        checked_at_unix: now_unix,
                        latest_version: None,
                    },
                );
            }
            None
        }
    }
}

/// Check cached GitHub release status (at most once per 24h; 1h offline backoff).
pub fn check_for_update_cached(root: &Path) -> Option<UpdateNotice> {
    let base = release_base_url();
    check_for_update_with_fetcher(
        root,
        cache_file_path().as_deref(),
        env!("CARGO_PKG_VERSION"),
        is_update_check_disabled(),
        now_unix_secs(),
        || fetch_latest_version_fast(&base),
    )
}

/// Immediately query GitHub Releases (bypassing TTL cache and opt-out env) for
/// `doctrack update --check`.
pub fn check_for_update_now(root: &Path) -> UpdateCheckReport {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let base = release_base_url();
    match fetch_latest_version_fast(&base) {
        Ok(latest) => {
            if let Some(cp) = cache_file_path() {
                write_cache_atomic(
                    &cp,
                    &UpdateCheckCache {
                        checked_at_unix: now_unix_secs(),
                        latest_version: Some(latest.clone()),
                    },
                );
            }
            let update_available = is_newer_version(&current, &latest);
            let notice = update_available.then(|| UpdateNotice {
                current_version: current.clone(),
                latest_version: latest.clone(),
                recommended_flow: build_recommended_flow(root),
            });
            UpdateCheckReport {
                current_version: current,
                latest_version: Some(latest),
                update_available,
                notice,
                error: None,
            }
        }
        Err(err) => UpdateCheckReport {
            current_version: current,
            latest_version: None,
            update_available: false,
            notice: None,
            error: Some(err.to_string()),
        },
    }
}

/// Format an [`UpdateCheckReport`] for terminal output.
pub fn format_update_check(r: &UpdateCheckReport) -> String {
    if let Some(err) = &r.error {
        return format!(
            "doctrack v{} — could not check for updates: {err}",
            r.current_version
        );
    }
    if let Some(notice) = &r.notice {
        let mut out = format!(
            "Update available: doctrack {} → {}\nRecommended upgrade flow:\n",
            notice.current_version, notice.latest_version
        );
        for (i, step) in notice.recommended_flow.iter().enumerate() {
            out.push_str(&format!("  {}. {step}\n", i + 1));
        }
        return out.trim_end().to_string();
    }
    let latest = r.latest_version.as_deref().unwrap_or(&r.current_version);
    format!(
        "doctrack v{} is up to date (latest: v{latest}).",
        r.current_version
    )
}

/// Extract `metadata.version` from a `SKILL.md` file's leading YAML frontmatter.
pub fn extract_skill_version(content: &str) -> Option<String> {
    let rest = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))?;
    let mut offset = 0usize;
    let mut fm_end = None;
    for segment in rest.split_inclusive('\n') {
        let trimmed = segment.trim_end_matches(['\r', '\n']);
        if trimmed == "---" {
            fm_end = Some(offset);
            break;
        }
        offset += segment.len();
    }
    let fm_raw = &rest[..fm_end?];
    let doc: Value = serde_yaml::from_str(fm_raw).ok()?;
    let meta = doc.get("metadata")?;
    let ver = meta.get("version")?.as_str()?;
    Some(ver.trim().trim_start_matches('v').to_string())
}

/// Compare installed project-local (or global) `SKILL.md` version against the CLI version.
pub fn check_skill_version_drift(root: &Path) -> Option<SkillDriftNotice> {
    let cli_version = env!("CARGO_PKG_VERSION").to_string();
    let local_skill = root
        .join(".agents")
        .join("skills")
        .join("doctrack")
        .join("SKILL.md");

    let (scope, skill_path, fix_command) = if local_skill.is_file() {
        (
            "project".to_string(),
            ".agents/skills/doctrack/SKILL.md".to_string(),
            "doctrack install-skill".to_string(),
        )
    } else if !is_update_check_disabled()
        && let Some(home) = home_dir()
        && home
            .join(".agents")
            .join("skills")
            .join("doctrack")
            .join("SKILL.md")
            .is_file()
    {
        let global_path = home
            .join(".agents")
            .join("skills")
            .join("doctrack")
            .join("SKILL.md");
        (
            "global".to_string(),
            global_path.display().to_string(),
            "doctrack install-skill --global".to_string(),
        )
    } else {
        return None;
    };

    let full_path = if scope == "project" {
        local_skill
    } else {
        PathBuf::from(&skill_path)
    };
    let raw = fs::read_to_string(&full_path).ok()?;
    let installed_version = extract_skill_version(&raw)?;
    if is_newer_version(&installed_version, &cli_version) {
        Some(SkillDriftNotice {
            installed_version,
            cli_version,
            scope,
            skill_path,
            fix_command,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert_eq!(parse_semver("v4.0.1"), Some((4, 0, 1)));
        assert_eq!(parse_semver("4.10.2"), Some((4, 10, 2)));
        assert!(!is_newer_version("4.0.1", "4.0.1"));
        assert!(!is_newer_version("4.0.2", "v4.0.1"));
        assert!(is_newer_version("4.0.0", "v4.0.1"));
        assert!(is_newer_version("4.0.9", "4.0.10"));
        assert!(is_newer_version("3.9.9", "4.0.0"));
    }

    #[test]
    fn extract_skill_version_parses_metadata_version() {
        let md = "\
---
name: doctrack
description: demo
metadata:
  version: \"4.0.0\"
  author: liamstar97
---
# Body
";
        assert_eq!(extract_skill_version(md).as_deref(), Some("4.0.0"));
        assert_eq!(extract_skill_version("# No frontmatter"), None);
    }

    #[test]
    fn cached_update_check_honors_ttl_without_network() {
        let dir = std::env::temp_dir().join(format!("doctrack-uc-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cache_file = dir.join("update-check.json");

        // 1. Cache miss invokes fetcher and persists result
        let now = 1_700_000_000u64;
        let first =
            check_for_update_with_fetcher(&dir, Some(&cache_file), "4.0.0", false, now, || {
                Ok("4.1.0".to_string())
            })
            .expect("should report available update");
        assert_eq!(first.latest_version, "4.1.0");
        assert!(cache_file.exists());

        // 2. Within 24h TTL, fetcher is NOT invoked
        let second = check_for_update_with_fetcher(
            &dir,
            Some(&cache_file),
            "4.0.0",
            false,
            now + 600,
            || panic!("fetcher must not run while cache is warm"),
        )
        .expect("should reuse warm cache");
        assert_eq!(second.latest_version, "4.1.0");

        // 3. Expired cache with offline error enters 1h backoff without erroring
        let err_res = check_for_update_with_fetcher(
            &dir,
            Some(&cache_file),
            "4.0.0",
            false,
            now + UPDATE_CHECK_TTL_SECS + 10,
            || bail!("offline"),
        );
        assert!(err_res.is_none());
        let backoff = check_for_update_with_fetcher(
            &dir,
            Some(&cache_file),
            "4.0.0",
            false,
            now + UPDATE_CHECK_TTL_SECS + 100,
            || panic!("fetcher must respect error backoff"),
        );
        assert!(backoff.is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
