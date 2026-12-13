//! A small `.gitignore` matcher, enough to tell when a note names a file that
//! git never tracks (build output, local eval results, installed packages).
//!
//! It reads the project's root `.gitignore` and `.git/info/exclude`. Nested
//! `.gitignore` files are not read. Rules follow git's basics: `#` comments,
//! `!` negation (last match wins), a trailing `/` for directories, a leading
//! or inner `/` to anchor at the root, and `*`, `?`, `**` globs.

use std::path::Path;

use globset::{Glob, GlobMatcher};

struct Rule {
    matcher: GlobMatcher,
    negate: bool,
    dir_only: bool,
}

/// Ignore rules from a project's root `.gitignore` and `.git/info/exclude`.
#[derive(Default)]
pub struct GitIgnore {
    rules: Vec<Rule>,
}

impl GitIgnore {
    /// Load the rules for the project at `root`. Missing files mean no rules.
    pub fn load(root: &Path) -> Self {
        let mut text = String::new();
        for f in [".gitignore", ".git/info/exclude"] {
            if let Ok(s) = std::fs::read_to_string(root.join(f)) {
                text.push_str(&s);
                text.push('\n');
            }
        }
        Self::parse(&text)
    }

    /// Build rules from `.gitignore` text.
    pub fn parse(text: &str) -> Self {
        let mut rules = Vec::new();
        for raw in text.lines() {
            let line = raw.trim_end();
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (negate, line) = match line.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let dir_only = line.ends_with('/');
            let pat = line.trim_end_matches('/');
            if pat.is_empty() {
                continue;
            }
            let anchored = pat.contains('/');
            let pat = pat.trim_start_matches('/');
            let glob = if anchored {
                pat.to_string()
            } else {
                format!("**/{pat}")
            };
            let Ok(g) = globset::GlobBuilder::new(&glob)
                .literal_separator(true)
                .build()
                .or_else(|_| Glob::new(&glob))
            else {
                continue;
            };
            rules.push(Rule {
                matcher: g.compile_matcher(),
                negate,
                dir_only,
            });
        }
        Self { rules }
    }

    /// True when git would ignore `rel` (a root-relative path with `/`
    /// separators), either directly or because a parent directory is ignored.
    pub fn is_ignored(&self, rel: &str) -> bool {
        let rel = rel.trim_start_matches("./").trim_start_matches('/');
        if rel.is_empty() || self.rules.is_empty() {
            return false;
        }
        // Check each parent directory first, then the path itself, the way
        // git walks a tree: an ignored directory hides everything under it.
        let parts: Vec<&str> = rel.split('/').collect();
        for end in 1..=parts.len() {
            let candidate = parts[..end].join("/");
            let is_dir = end < parts.len();
            if self.decide(&candidate, is_dir) == Some(true) {
                return true;
            }
        }
        false
    }

    fn decide(&self, path: &str, is_dir: bool) -> Option<bool> {
        let mut verdict = None;
        for rule in &self.rules {
            if rule.dir_only && !is_dir {
                continue;
            }
            if rule.matcher.is_match(path) {
                verdict = Some(!rule.negate);
            }
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_common_rules() {
        let gi = GitIgnore::parse(
            "node_modules/\n.local/\n/public/runtimes/\npublic/java/*.jar\n*.tsbuildinfo\nspikes/*/results/\n!keep.tsbuildinfo\n# c\n",
        );
        assert!(gi.is_ignored("node_modules/next/dist/x.js"));
        assert!(gi.is_ignored("packages/a/node_modules/b.js"));
        assert!(gi.is_ignored(".local/evals/run/report.json"));
        assert!(gi.is_ignored("public/runtimes/java/lsp-worker.js"));
        assert!(gi.is_ignored("public/java/a.jar"));
        assert!(!gi.is_ignored("public/java/worker.js"));
        assert!(gi.is_ignored("app/x.tsbuildinfo"));
        assert!(!gi.is_ignored("keep.tsbuildinfo"));
        assert!(gi.is_ignored("spikes/leetcode/results/a.json"));
        assert!(!gi.is_ignored("lib/store.ts"));
        assert!(!gi.is_ignored("local/file.ts"));
    }
}
