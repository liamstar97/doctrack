//! Registers `doctrack-lsp` in Zed as an extra language server for the
//! languages doctrack indexes and for Markdown notes. All features come from
//! the server; this extension only finds the binary and starts it.

use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result};

const BINARY: &str = "doctrack-lsp";

/// The binary to start: `lsp.doctrack-lsp.binary.path` in Zed settings,
/// then `doctrack-lsp` on the worktree's PATH, then `~/.local/bin`, where
/// the doctrack installer puts it.
fn pick_binary(
    setting: Option<String>,
    on_path: Option<String>,
    home: Option<String>,
    exists: impl Fn(&str) -> bool,
) -> Result<String> {
    if let Some(path) = setting.filter(|p| !p.trim().is_empty()) {
        return Ok(path);
    }
    if let Some(path) = on_path {
        return Ok(path);
    }
    if let Some(home) = home {
        let local = format!("{}/.local/bin/{BINARY}", home.trim_end_matches('/'));
        if exists(&local) {
            return Ok(local);
        }
    }
    Err(format!(
        "{BINARY} was not found. Install it with `npx github:Imminent-Latency/doctrack`, \
         or set lsp.{BINARY}.binary.path in your Zed settings."
    ))
}

struct Doctrack;

impl zed::Extension for Doctrack {
    fn new() -> Self {
        Doctrack
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary = LspSettings::for_worktree(language_server_id.as_ref(), worktree)
            .ok()
            .and_then(|s| s.binary);
        let (path, args) = match binary {
            Some(b) => (b.path, b.arguments),
            None => (None, None),
        };
        let env = worktree.shell_env();
        let home = env
            .iter()
            .find(|(k, _)| k == "HOME")
            .map(|(_, v)| v.clone());
        let command = pick_binary(
            path,
            worktree.which(BINARY),
            home,
            // The extension runs sandboxed and cannot stat host files, so
            // trust the conventional install path and let Zed report a
            // failed start if it is missing.
            |_| true,
        )?;
        Ok(zed::Command {
            command,
            args: args.unwrap_or_default(),
            env,
        })
    }
}

zed::register_extension!(Doctrack);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_wins_then_path_then_local_bin() {
        let yes = |_: &str| true;
        let no = |_: &str| false;
        assert_eq!(
            pick_binary(
                Some("/opt/dt".into()),
                Some("/usr/bin/doctrack-lsp".into()),
                None,
                yes
            )
            .unwrap(),
            "/opt/dt"
        );
        assert_eq!(
            pick_binary(
                Some("  ".into()),
                Some("/usr/bin/doctrack-lsp".into()),
                None,
                yes
            )
            .unwrap(),
            "/usr/bin/doctrack-lsp"
        );
        assert_eq!(
            pick_binary(None, None, Some("/home/me/".into()), yes).unwrap(),
            "/home/me/.local/bin/doctrack-lsp"
        );
        let err = pick_binary(None, None, Some("/home/me".into()), no).unwrap_err();
        assert!(
            err.contains("npx github:Imminent-Latency/doctrack"),
            "{err}"
        );
    }
}
