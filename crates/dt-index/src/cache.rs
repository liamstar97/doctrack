use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::symbols::CodeSymbol;

/// Current on-disk symbol cache format version. Version 2 added the parent
/// type, name column and body span to every symbol.
pub const CACHE_SCHEMA_VERSION: u32 = 2;

const CACHE_DIR_NAME: &str = ".cache";
const CACHE_FILE_NAME: &str = "symbols-v1.json";

/// Return `.doctrack/.cache/`.
pub fn cache_dir(vault_root: &Path) -> PathBuf {
    vault_root.join(CACHE_DIR_NAME)
}

/// Return `.doctrack/.cache/symbols-v1.json`.
pub fn cache_file_path(vault_root: &Path) -> PathBuf {
    cache_dir(vault_root).join(CACHE_FILE_NAME)
}

/// Diagnostic inspection report for `.doctrack/.cache/symbols-v1.json`.
#[derive(Debug, Clone, Serialize)]
pub struct CacheStatus {
    pub path: String,
    pub exists: bool,
    pub valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached_doctrack_version: Option<String>,
    pub current_doctrack_version: String,
    pub size_bytes: u64,
    pub cached_files: usize,
    pub cached_symbols: usize,
    pub fresh_files: usize,
    pub stale_files: usize,
}

/// Result returned by clearing `.doctrack/.cache/`.
#[derive(Debug, Clone, Serialize)]
pub struct CacheClearResult {
    pub path: String,
    pub removed: bool,
    pub bytes_freed: u64,
}

/// Persistent mtime/size-keyed tree-sitter symbol cache stored in `.doctrack/.cache/`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolCache {
    pub schema_version: u32,
    pub doctrack_version: String,
    pub files: BTreeMap<String, CachedFile>,
}

/// Cached extraction result for a single source file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFile {
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub size: u64,
    pub symbols: Vec<CodeSymbol>,
}

impl Default for SymbolCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SymbolCache {
    /// Create an empty cache tagged with the current schema and package version.
    pub fn new() -> Self {
        Self {
            schema_version: CACHE_SCHEMA_VERSION,
            doctrack_version: env!("CARGO_PKG_VERSION").to_string(),
            files: BTreeMap::new(),
        }
    }

    /// Load the cache from `.doctrack/.cache/symbols-v1.json`.
    ///
    /// Missing, unreadable, corrupt, or version-mismatched cache files return
    /// an empty cache so builds always degrade safely to a fresh parse.
    pub fn load(vault_root: &Path) -> Self {
        let cache_path = vault_root.join(CACHE_DIR_NAME).join(CACHE_FILE_NAME);
        let Ok(raw) = std::fs::read_to_string(&cache_path) else {
            return Self::new();
        };
        let Ok(parsed) = serde_json::from_str::<Self>(&raw) else {
            debug!("ignoring corrupt symbol cache at {}", cache_path.display());
            return Self::new();
        };
        if parsed.schema_version != CACHE_SCHEMA_VERSION
            || parsed.doctrack_version != env!("CARGO_PKG_VERSION")
        {
            debug!(
                "invalidating symbol cache at {} (schema={}, version={})",
                cache_path.display(),
                parsed.schema_version,
                parsed.doctrack_version
            );
            return Self::new();
        }
        parsed
    }

    /// Look up cached symbols for `rel_path` when mtime and byte size match.
    pub fn get(
        &self,
        rel_path: &str,
        mtime_secs: i64,
        mtime_nanos: u32,
        size: u64,
    ) -> Option<&[CodeSymbol]> {
        let entry = self.files.get(rel_path)?;
        if entry.mtime_secs == mtime_secs && entry.mtime_nanos == mtime_nanos && entry.size == size
        {
            Some(&entry.symbols)
        } else {
            None
        }
    }

    /// Atomically persist the cache to `.doctrack/.cache/symbols-v1.json`.
    pub fn save(&self, vault_root: &Path) {
        if !vault_root.exists() {
            return;
        }
        let cache_dir = vault_root.join(CACHE_DIR_NAME);
        if let Err(e) = std::fs::create_dir_all(&cache_dir) {
            warn!("failed to create cache dir {}: {e}", cache_dir.display());
            return;
        }

        let Ok(serialized) = serde_json::to_string(self) else {
            warn!("failed to serialize symbol cache");
            return;
        };

        let tmp_name = format!(
            "{CACHE_FILE_NAME}.{}.{:?}.tmp",
            std::process::id(),
            std::thread::current().id()
        );
        let tmp_path = cache_dir.join(tmp_name);
        let final_path = cache_dir.join(CACHE_FILE_NAME);

        if let Err(e) = std::fs::write(&tmp_path, serialized) {
            warn!("failed to write symbol cache temp file: {e}");
            let _ = std::fs::remove_file(&tmp_path);
            return;
        }

        if let Err(e) = std::fs::rename(&tmp_path, &final_path) {
            warn!("failed to atomically replace symbol cache: {e}");
            let _ = std::fs::remove_file(&tmp_path);
        }
    }

    /// Inspect cache health, cached symbol counts, and per-file freshness without parsing.
    pub fn inspect(project_root: &Path, vault_root: &Path) -> CacheStatus {
        let path = cache_file_path(vault_root);
        let display_path = path
            .strip_prefix(project_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let current_version = env!("CARGO_PKG_VERSION").to_string();

        let Ok(meta) = std::fs::metadata(&path) else {
            return CacheStatus {
                path: display_path,
                exists: false,
                valid: false,
                invalid_reason: None,
                schema_version: None,
                cached_doctrack_version: None,
                current_doctrack_version: current_version,
                size_bytes: 0,
                cached_files: 0,
                cached_symbols: 0,
                fresh_files: 0,
                stale_files: 0,
            };
        };

        let size_bytes = meta.len();
        let raw = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                return CacheStatus {
                    path: display_path,
                    exists: true,
                    valid: false,
                    invalid_reason: Some(format!("unreadable: {e}")),
                    schema_version: None,
                    cached_doctrack_version: None,
                    current_doctrack_version: current_version,
                    size_bytes,
                    cached_files: 0,
                    cached_symbols: 0,
                    fresh_files: 0,
                    stale_files: 0,
                };
            }
        };

        let Ok(parsed) = serde_json::from_str::<Self>(&raw) else {
            return CacheStatus {
                path: display_path,
                exists: true,
                valid: false,
                invalid_reason: Some("corrupt JSON".to_string()),
                schema_version: None,
                cached_doctrack_version: None,
                current_doctrack_version: current_version,
                size_bytes,
                cached_files: 0,
                cached_symbols: 0,
                fresh_files: 0,
                stale_files: 0,
            };
        };

        if parsed.schema_version != CACHE_SCHEMA_VERSION
            || parsed.doctrack_version != current_version
        {
            let reason = if parsed.schema_version != CACHE_SCHEMA_VERSION {
                format!(
                    "schema mismatch (cached={}, expected={CACHE_SCHEMA_VERSION})",
                    parsed.schema_version
                )
            } else {
                format!(
                    "version mismatch (cached={}, current={current_version})",
                    parsed.doctrack_version
                )
            };
            return CacheStatus {
                path: display_path,
                exists: true,
                valid: false,
                invalid_reason: Some(reason),
                schema_version: Some(parsed.schema_version),
                cached_doctrack_version: Some(parsed.doctrack_version),
                current_doctrack_version: current_version,
                size_bytes,
                cached_files: 0,
                cached_symbols: 0,
                fresh_files: 0,
                stale_files: 0,
            };
        }

        let cached_files = parsed.files.len();
        let mut cached_symbols = 0usize;
        let mut fresh_files = 0usize;
        let mut stale_files = 0usize;

        for (rel_path, entry) in &parsed.files {
            cached_symbols += entry.symbols.len();
            if let Some((sec, nano, sz)) = file_stamp(&project_root.join(rel_path))
                && sec == entry.mtime_secs
                && nano == entry.mtime_nanos
                && sz == entry.size
            {
                fresh_files += 1;
            } else {
                stale_files += 1;
            }
        }

        CacheStatus {
            path: display_path,
            exists: true,
            valid: true,
            invalid_reason: None,
            schema_version: Some(parsed.schema_version),
            cached_doctrack_version: Some(parsed.doctrack_version),
            current_doctrack_version: current_version,
            size_bytes,
            cached_files,
            cached_symbols,
            fresh_files,
            stale_files,
        }
    }

    /// Remove `.doctrack/.cache/` and return the number of bytes freed.
    pub fn clear(vault_root: &Path) -> std::io::Result<CacheClearResult> {
        let dir = cache_dir(vault_root);
        let display_path = vault_root
            .parent()
            .and_then(|root| dir.strip_prefix(root).ok())
            .unwrap_or(&dir)
            .to_string_lossy()
            .replace('\\', "/");

        if !dir.exists() {
            return Ok(CacheClearResult {
                path: display_path,
                removed: false,
                bytes_freed: 0,
            });
        }

        let mut bytes_freed = 0u64;
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            if let Ok(meta) = entry.metadata() {
                bytes_freed += meta.len();
            }
        }

        std::fs::remove_dir_all(&dir)?;
        Ok(CacheClearResult {
            path: display_path,
            removed: true,
            bytes_freed,
        })
    }
}

/// Read `(mtime_secs, mtime_nanos, size)` for cache key validation.
pub fn file_stamp(path: &Path) -> Option<(i64, u32, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let duration = modified.duration_since(UNIX_EPOCH).ok()?;
    let secs = i64::try_from(duration.as_secs()).ok()?;
    Some((secs, duration.subsec_nanos(), meta.len()))
}
