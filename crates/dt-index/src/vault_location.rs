//! Where a project's vault lives.
//!
//! In shared mode the vault is `.doctrack/` at the repo root and is
//! committed. In personal mode it lives in doctrack's data folder, outside
//! the repo, and a per-user file (`vaults.json` in the data folder) maps the
//! repo to it. `DOCTRACK_VAULT` overrides both. The CLI and the language
//! server find the vault through [`locate`], so every tool agrees.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The vault folder's name at the repo root in shared mode.
pub const SHARED_DIR: &str = ".doctrack";

/// File in a personal vault that records which repo it belongs to.
pub const REPO_FILE: &str = ".repo.json";

const CONFIG_FILE: &str = "vaults.json";
const CONFIG_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Shared,
    Personal,
}

impl Mode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "shared" => Some(Mode::Shared),
            "personal" => Some(Mode::Personal),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Shared => "shared",
            Mode::Personal => "personal",
        }
    }
}

/// How [`locate`] found the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// `DOCTRACK_VAULT` is set.
    Env,
    /// The per-user config maps the repo to a personal vault.
    Config,
    /// `.doctrack/` at the repo root, which may not exist yet.
    Repo,
}

#[derive(Debug, Clone, Serialize)]
pub struct VaultLocation {
    pub path: PathBuf,
    pub mode: Mode,
    pub source: Source,
    pub exists: bool,
}

/// Find the vault for the project at `root`.
pub fn locate(root: &Path) -> VaultLocation {
    let shared = root.join(SHARED_DIR);
    let (path, source) =
        if let Some(v) = std::env::var_os("DOCTRACK_VAULT").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(v);
            (if p.is_absolute() { p } else { root.join(p) }, Source::Env)
        } else if let Some(p) = mapped_vault(root) {
            (p, Source::Config)
        } else {
            (shared.clone(), Source::Repo)
        };
    let mode = if same_path(&path, &shared) {
        Mode::Shared
    } else {
        Mode::Personal
    };
    let exists = path.is_dir();
    VaultLocation {
        path,
        mode,
        source,
        exists,
    }
}

/// The vault folder for the project at `root`.
pub fn vault_root(root: &Path) -> PathBuf {
    locate(root).path
}

/// doctrack's per-user data folder. `DOCTRACK_DATA_DIR` overrides it.
pub fn data_dir() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(p) = env("DOCTRACK_DATA_DIR") {
        return Some(p);
    }
    if let Some(p) = env("XDG_DATA_HOME") {
        return Some(p.join("doctrack"));
    }
    #[cfg(windows)]
    if let Some(p) = env("APPDATA") {
        return Some(p.join("doctrack"));
    }
    let home = env("HOME").or_else(|| env("USERPROFILE"))?;
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/Application Support/doctrack"));
    }
    Some(home.join(".local/share/doctrack"))
}

/// Where `doctrack mode personal` puts this repo's vault: one folder per
/// repo, named after the repo with a short hash of its path.
pub fn personal_vault_dir(root: &Path) -> Option<PathBuf> {
    let key = repo_key(root);
    let name = Path::new(&key)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "repo".to_string());
    let hash = format!("{:x}", Sha256::digest(key.as_bytes()));
    Some(
        data_dir()?
            .join("vaults")
            .join(format!("{name}-{}", &hash[..8])),
    )
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Config {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    vaults: BTreeMap<String, PathBuf>,
}

fn config_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join(CONFIG_FILE))
}

fn read_config() -> Config {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_config(config: &Config) -> Result<()> {
    let path = config_path().context("no data folder: set HOME or DOCTRACK_DATA_DIR")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(config)? + "\n")
        .with_context(|| format!("writing {}", path.display()))
}

fn mapped_vault(root: &Path) -> Option<PathBuf> {
    read_config().vaults.get(&repo_key(root)).cloned()
}

/// Map the repo at `root` to a personal vault at `vault`, and record the
/// repo in the vault.
pub fn register(root: &Path, vault: &Path) -> Result<()> {
    let mut config = read_config();
    config.schema = CONFIG_SCHEMA;
    config.vaults.insert(repo_key(root), vault.to_path_buf());
    write_config(&config)?;
    let record = serde_json::json!({ "schema": CONFIG_SCHEMA, "repo": repo_key(root) });
    std::fs::write(
        vault.join(REPO_FILE),
        serde_json::to_string_pretty(&record)? + "\n",
    )?;
    Ok(())
}

/// Remove the repo's mapping. Returns the vault it pointed at.
pub fn unregister(root: &Path) -> Result<Option<PathBuf>> {
    let mut config = read_config();
    let old = config.vaults.remove(&repo_key(root));
    if old.is_some() {
        config.schema = CONFIG_SCHEMA;
        write_config(&config)?;
    }
    Ok(old)
}

/// The config key for a repo: its canonical path.
fn repo_key(root: &Path) -> String {
    root.canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/")
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_round_trips() {
        for m in [Mode::Shared, Mode::Personal] {
            assert_eq!(Mode::parse(m.as_str()), Some(m));
        }
        assert_eq!(Mode::parse("team"), None);
    }
}
