use std::collections::BTreeMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::symbols::CodeSymbol;

/// Current on-disk symbol cache format version.
pub const CACHE_SCHEMA_VERSION: u32 = 1;

const CACHE_DIR_NAME: &str = ".cache";
const CACHE_FILE_NAME: &str = "symbols-v1.json";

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
}

/// Read `(mtime_secs, mtime_nanos, size)` for cache key validation.
pub fn file_stamp(path: &Path) -> Option<(i64, u32, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let duration = modified.duration_since(UNIX_EPOCH).ok()?;
    let secs = i64::try_from(duration.as_secs()).ok()?;
    Some((secs, duration.subsec_nanos(), meta.len()))
}
