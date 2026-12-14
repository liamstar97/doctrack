use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture {
    root: PathBuf,
    _guard: TempDir,
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "doctrack-cli-test-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".doctrack")).unwrap();
        Self {
            _guard: TempDir(root.clone()),
            root,
        }
    }

    fn write(&self, rel: &str, contents: &str) -> PathBuf {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, contents).unwrap();
        path
    }

    fn note(&self, rel: &str, contents: &str) -> PathBuf {
        self.write(&format!(".doctrack/{rel}"), contents)
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with_env(args, &[("DOCTRACK_NO_UPDATE_CHECK", Some("1"))])
    }

    fn run_with_env(&self, args: &[&str], extra_env: &[(&str, Option<&str>)]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_doctrack"));
        cmd.args(args)
            .current_dir(&self.root)
            .env("DOCTRACK_ROOT", &self.root);
        for (k, v) in extra_env {
            match v {
                Some(val) => {
                    cmd.env(k, val);
                }
                None => {
                    cmd.env_remove(k);
                }
            }
        }
        cmd.output().unwrap()
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn today_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

#[test]
fn cli_query_commands_and_json_parity() {
    let fx = Fixture::new("queries");
    let today = today_utc();
    fx.write(
        "src/auth.rs",
        "pub struct SessionManager;\npub fn authenticate() -> bool { true }\n",
    );
    fx.write(
        "AGENTS.md",
        "<!-- doctrack:start -->\n## Doctrack\n<!-- doctrack:end -->\n",
    );
    fx.write("CLAUDE.md", "@AGENTS.md\n");
    fx.write("GEMINI.md", "@AGENTS.md\n");

    fx.note(
        "_project.md",
        &format!(
            "---\nproject: demo\ntype: index\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Demo\n\n- [[features/auth|Auth]]\n"
        ),
    );
    fx.note(
        "features/auth.md",
        &format!(
            "---\nfeature: auth\ntype: feature\nfiles:\n  - src/auth.rs\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Authentication\n\nManages `SessionManager` and `authenticate`. UniqueBodyTokenHere.\n\nLink to [[_project|Demo]].\n"
        ),
    );

    // coverage --json
    let cov = fx.run(&["--json", "coverage"]);
    assert!(cov.status.success(), "{}", stderr(&cov));
    let cov_json: serde_json::Value = serde_json::from_str(&stdout(&cov)).unwrap();
    assert_eq!(cov_json["total_notes"], 2);
    assert_eq!(cov_json["code_files"], 1);
    assert_eq!(cov_json["stale_references"], 0);

    // docs + impact + resolve
    let docs = fx.run(&["docs", "src/auth.rs", "--json"]);
    assert!(docs.status.success());
    let docs_json: serde_json::Value = serde_json::from_str(&stdout(&docs)).unwrap();
    assert_eq!(docs_json["found"], true);
    assert!(!docs_json["verified"].as_array().unwrap().is_empty());

    let impact = fx.run(&["impact", "src/auth.rs", "--json"]);
    assert!(impact.status.success());
    let impact_json: serde_json::Value = serde_json::from_str(&stdout(&impact)).unwrap();
    assert!(!impact_json["impacted"].as_array().unwrap().is_empty());

    let resolve = fx.run(&["resolve", "SessionManager", "--json"]);
    assert!(resolve.status.success());
    let resolve_json: serde_json::Value = serde_json::from_str(&stdout(&resolve)).unwrap();
    assert_eq!(resolve_json["locations"].as_array().unwrap().len(), 1);

    // stale + validate --all --strict
    let stale = fx.run(&["stale"]);
    assert!(stale.status.success());
    assert!(stdout(&stale).contains("No stale references"));

    let val = fx.run(&["validate", "--all", "--strict"]);
    assert!(val.status.success(), "{}", stdout(&val));

    // refresh ignores AGENTS.md / CLAUDE.md / GEMINI.md and reports clean
    let ref_out = fx.run(&["refresh"]);
    assert!(ref_out.status.success());
    // The fixture records no doctrack_version or doctrack.toml, so refresh
    // also recommends a reconcile pass; it only passes that on.
    assert!(
        stdout(&ref_out)
            .trim()
            .starts_with("All documentation is up to date. No refresh needed."),
        "{}",
        stdout(&ref_out)
    );

    // search finds note body-only tokens too
    let srch = fx.run(&["search", "UniqueBodyTokenHere", "--json"]);
    assert!(srch.status.success());
    let srch_json: serde_json::Value = serde_json::from_str(&stdout(&srch)).unwrap();
    assert!(!srch_json["hits"].as_array().unwrap().is_empty());

    // legacy flags still work; unknown flags exit 2
    let leg_cov = fx.run(&["--coverage"]);
    assert!(leg_cov.status.success());

    let bad = fx.run(&["--bogus-flag"]);
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn validate_exit_codes_and_schema_checks() {
    let fx = Fixture::new("validate-exit");
    fx.write("src/real.rs", "pub fn real() {}\n");
    fx.note(
        "features/warn-only.md",
        "---\ntype: feature\nfiles:\n  - src/real.rs\ntags:\n  - doctrack/type/feature\n---\n# Warn Only\n",
    );
    fx.note(
        "features/error.md",
        "---\ntype: feature\nfiles:\n  - src/missing.rs\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Error\n",
    );

    // Warning-only note passes non-strict, fails --strict
    let non_strict = fx.run(&["validate", "features/warn-only.md"]);
    assert!(non_strict.status.success());
    let strict = fx.run(&["validate", "features/warn-only.md", "--strict"]);
    assert_eq!(strict.status.code(), Some(1));

    // Error note fails non-strict
    let err = fx.run(&["validate", "features/error.md"]);
    assert_eq!(err.status.code(), Some(1));
}

#[test]
fn mv_and_backlinks_rewrite_preserving_anchors_and_aliases() {
    let fx = Fixture::new("mv");
    fx.note(
        "features/old-auth.md",
        "---\ntype: feature\nstatus: active\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Old Auth\n",
    );
    let caller = fx.note(
        "concepts/security.md",
        "---\ntype: concept\nstatus: active\ntags:\n  - doctrack/type/concept\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Security\n\n\
         - Path: [[features/old-auth]]\n\
         - Anchor + alias: [[features/old-auth#Flow|Auth Flow]]\n\
         - Stem + block: [[old-auth#^b1]]\n\
         - Inline code untouched: `[[features/old-auth]]`\n\n\
         ```markdown\n[[features/old-auth]]\n```\n",
    );

    let bl = fx.run(&["backlinks", "features/old-auth.md", "--json"]);
    assert!(bl.status.success());
    let bl_json: serde_json::Value = serde_json::from_str(&stdout(&bl)).unwrap();
    // Deduplicated by (source_note, normalized_target): "features/old-auth" and "old-auth"
    assert_eq!(bl_json["backlinks"].as_array().unwrap().len(), 2);

    // dry-run leaves everything untouched
    let dry = fx.run(&[
        "mv",
        "features/old-auth.md",
        "features/new-auth.md",
        "--dry-run",
    ]);
    assert!(dry.status.success());
    assert!(fx.root.join(".doctrack/features/old-auth.md").exists());
    assert!(!fx.root.join(".doctrack/features/new-auth.md").exists());

    // real move rewrites prose links and leaves code/fenced spans untouched
    let mv_out = fx.run(&[
        "mv",
        "features/old-auth.md",
        "features/new-auth.md",
        "--json",
    ]);
    assert!(mv_out.status.success(), "{}", stderr(&mv_out));
    let mv_json: serde_json::Value = serde_json::from_str(&stdout(&mv_out)).unwrap();
    assert_eq!(mv_json["links_rewritten"], 3);
    assert!(!fx.root.join(".doctrack/features/old-auth.md").exists());
    assert!(fx.root.join(".doctrack/features/new-auth.md").exists());

    let updated = fs::read_to_string(&caller).unwrap();
    assert!(updated.contains("- Path: [[features/new-auth]]"));
    assert!(updated.contains("- Anchor + alias: [[features/new-auth#Flow|Auth Flow]]"));
    assert!(updated.contains("- Stem + block: [[features/new-auth#^b1]]"));
    assert!(updated.contains("`[[features/old-auth]]`"));
    assert!(updated.contains("```markdown\n[[features/old-auth]]\n```"));
}

#[test]
fn property_links_count_for_backlinks_validate_and_mv() {
    let fx = Fixture::new("proplinks");
    fx.note(
        "features/auth.md",
        "---\ntype: feature\nstatus: active\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Auth\n",
    );
    let comp = fx.note(
        "components/auth/token-store.md",
        "---\ntype: component\nfeature: \"[[features/auth]]\"\ndepends_on:\n  - \"[[features/auth|Auth]]\"\n  - \"[[features/gone]]\"\naliases:\n  - Auth\nsummary: \"Keeps tokens.\"\nstatus: active\ntags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Token Store\n\nNo body links here.\n",
    );

    // A frontmatter-only link shows up as a backlink.
    let bl = fx.run(&["backlinks", "features/auth.md", "--json"]);
    assert!(bl.status.success(), "{}", stderr(&bl));
    let bl_json: serde_json::Value = serde_json::from_str(&stdout(&bl)).unwrap();
    assert_eq!(bl_json["backlinks"].as_array().unwrap().len(), 1);

    // A broken property link is reported with its property; the alias clash warns.
    let val = fx.run(&["validate", "components/auth/token-store.md", "--json"]);
    let text = stdout(&val);
    assert!(
        text.contains("[[features/gone]] (in property `depends_on`)"),
        "{text}"
    );
    assert!(text.contains("alias_collision"), "{text}");

    // Embeds of non-note vault files resolve when the file exists.
    fx.write(
        ".doctrack/_views.base",
        "views:\n  - type: table\n    name: Decisions\n",
    );
    fx.note(
        "guides/views.md",
        "---\ntype: guide\nstatus: active\ntags:\n  - doctrack/type/guide\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Views\n\n![[_views.base#Decisions]]\n\n![[missing.base]]\n",
    );
    let views = fx.run(&["validate", "guides/views.md", "--json"]);
    let views_text = stdout(&views);
    assert!(!views_text.contains("[[_views.base"), "{views_text}");
    assert!(views_text.contains("[[missing.base]]"), "{views_text}");

    // mv rewrites links inside frontmatter too.
    let mv_out = fx.run(&["mv", "features/auth.md", "features/identity.md", "--json"]);
    assert!(mv_out.status.success(), "{}", stderr(&mv_out));
    let updated = fs::read_to_string(&comp).unwrap();
    assert!(
        updated.contains("feature: \"[[features/identity]]\""),
        "{updated}"
    );
    assert!(
        updated.contains("  - \"[[features/identity|Auth]]\""),
        "{updated}"
    );
}

#[test]
fn setup_hooks_supports_all_harnesses_and_git_idempotently() {
    let fx = Fixture::new("hooks");
    fs::create_dir_all(fx.root.join(".git/hooks")).unwrap();
    fx.write(".git/hooks/pre-commit", "#!/bin/sh\necho custom-check\n");
    fx.write(
        ".claude/settings.json",
        r#"{
  "permissions": { "allow": ["Bash(cargo *)"] },
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "doctrack-mcp --coverage" }] }],
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "echo keep-me" }] },
      { "matcher": "mcp__obsidian__write_note", "hooks": [{ "type": "command", "command": "doctrack-mcp --validate-note" }] }
    ]
  }
}"#,
    );

    for target in ["claude", "gemini", "cursor", "codex", "copilot", "git"] {
        let out = fx.run(&["setup-hooks", target]);
        assert!(out.status.success(), "{target}: {}", stderr(&out));
    }

    // Claude keeps custom permissions + Bash hook, replaces legacy doctrack-mcp / mcp__obsidian__
    let claude = fs::read_to_string(fx.root.join(".claude/settings.json")).unwrap();
    assert!(claude.contains("Bash(cargo *)"));
    assert!(claude.contains("echo keep-me"));
    assert!(!claude.contains("doctrack-mcp"));
    assert!(!claude.contains("mcp__obsidian__"));
    assert!(claude.contains("doctrack coverage"));
    assert!(claude.contains("Write|Edit|MultiEdit"));

    assert!(fx.root.join(".gemini/settings.json").exists());
    assert!(fx.root.join(".cursor/hooks.json").exists());
    assert!(fx.root.join(".codex/hooks.json").exists());
    assert!(fx.root.join(".github/hooks/doctrack.json").exists());

    // Git pre-commit preserves custom hook and is idempotent on second run
    let pre = fs::read_to_string(fx.root.join(".git/hooks/pre-commit")).unwrap();
    assert!(pre.contains("echo custom-check"));
    assert!(pre.contains("doctrack validate --all"));

    let out2 = fx.run(&["setup-hooks", "git"]);
    assert!(out2.status.success());
    let pre2 = fs::read_to_string(fx.root.join(".git/hooks/pre-commit")).unwrap();
    assert_eq!(pre2.matches("doctrack pre-commit >>>").count(), 1);
}

#[test]
fn migrate_handles_all_instruction_collision_cases_and_vault_upgrades() {
    // Case 1: Neither AGENTS.md nor CLAUDE.md exists
    {
        let fx = Fixture::new("mig-case1");
        let dry = fx.run(&["migrate", "--dry-run"]);
        assert!(dry.status.success());
        assert!(!fx.root.join("AGENTS.md").exists());

        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success());
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "neither_exists");
        assert!(
            fx.root
                .join("AGENTS.md")
                .read_to_string()
                .unwrap()
                .contains("<!-- doctrack:start -->")
        );
        assert_eq!(
            fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap(),
            "@AGENTS.md\n"
        );
    }

    // Case 2: Only AGENTS.md exists
    {
        let fx = Fixture::new("mig-case2");
        fx.write("AGENTS.md", "# Build\n\nRun `cargo test`.\n");
        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success());
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "only_agents_md");
        let agents = fs::read_to_string(fx.root.join("AGENTS.md")).unwrap();
        assert!(agents.contains("Run `cargo test`."));
        assert!(agents.contains("<!-- doctrack:start -->"));
        assert_eq!(
            fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap(),
            "@AGENTS.md\n"
        );
    }

    // Case 3a: Only CLAUDE.md exists (Doctrack-only)
    {
        let fx = Fixture::new("mig-case3a");
        fx.write(
            "CLAUDE.md",
            "# Doctrack\n\nOld instructions.\n## Vault connection\nOld mcp.\n",
        );
        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success());
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "only_claude_md_doctrack_only");
        assert_eq!(
            fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap(),
            "@AGENTS.md\n"
        );
    }

    // Case 3b: Only CLAUDE.md exists (Doctrack + custom project rules)
    {
        let fx = Fixture::new("mig-case3b");
        fx.write(
            "CLAUDE.md",
            "# Doctrack\n\nLegacy block.\n\n# Custom Rules\n\nKeep me intact.\n",
        );
        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success());
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "only_claude_md_with_custom");
        let claude = fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap();
        assert!(claude.starts_with("@AGENTS.md\n"));
        assert!(claude.contains("# Custom Rules"));
        assert!(claude.contains("Keep me intact."));
        assert!(!claude.contains("Legacy block."));
    }

    // Case 4: Symlink pair CLAUDE.md -> AGENTS.md
    #[cfg(unix)]
    {
        let fx = Fixture::new("mig-case4");
        fx.write("AGENTS.md", "# Custom\n\nStay here.\n");
        std::os::unix::fs::symlink("AGENTS.md", fx.root.join("CLAUDE.md")).unwrap();
        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success());
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "symlink_pair");
        assert!(
            fs::symlink_metadata(fx.root.join("CLAUDE.md"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let agents = fs::read_to_string(fx.root.join("AGENTS.md")).unwrap();
        assert!(agents.contains("Stay here."));
        assert!(agents.contains("<!-- doctrack:start -->"));
    }

    // Case 5: Both exist and CLAUDE.md already imports @AGENTS.md (plus duplicate legacy # Doctrack)
    {
        let fx = Fixture::new("mig-case5");
        fx.write("AGENTS.md", "# Project\n");
        fx.write(
            "CLAUDE.md",
            "@AGENTS.md\n\n# Doctrack\n\nDuplicate legacy.\n\n# Claude Specific\n\nKeep.\n",
        );
        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success());
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "both_with_import");
        let claude = fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap();
        assert!(claude.contains("@AGENTS.md"));
        assert!(claude.contains("# Claude Specific"));
        assert!(!claude.contains("Duplicate legacy."));
    }

    // Case 6: True collision + ambiguous mention + .mcp.json partial preservation + vault upgrade
    {
        let fx = Fixture::new("mig-case6");
        fx.write("AGENTS.md", "# Agent Guide\n\nExisting rules.\n");
        fx.write(
            "CLAUDE.md",
            "# Team Rules\n\nAlso remember doctrack vault conventions when editing.\n",
        );
        fx.write(
            ".mcp.json",
            r#"{
  "mcpServers": {
    "obsidian": { "command": "npx", "args": ["@bitbonsai/mcpvault@latest", ".doctrack"] },
    "doctrack": { "command": "doctrack-mcp" },
    "linear": { "command": "npx", "args": ["linear-mcp"] }
  }
}"#,
        );
        fx.note(".gitignore", ".obsidian/workspace.json\n");
        fx.note(
            "_project.md",
            "---\nproject: demo\ntype: index\ndoctrack_version: \"3.0.0\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Demo\n\nProse mentions doctrack/audience/claude explicitly.\n",
        );

        let out = fx.run(&["migrate", "--json"]);
        assert!(out.status.success(), "{}", stderr(&out));
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        assert_eq!(j["instruction_case"], "true_collision");
        assert!(!j["warnings"].as_array().unwrap().is_empty());

        // Ambiguous mention in CLAUDE.md must NOT be deleted; @AGENTS.md prepended
        let claude = fs::read_to_string(fx.root.join("CLAUDE.md")).unwrap();
        assert!(claude.starts_with("@AGENTS.md\n"));
        assert!(claude.contains("Also remember doctrack vault conventions"));

        // .mcp.json preserves `linear` while removing `obsidian` & `doctrack`
        let mcp = fs::read_to_string(fx.root.join(".mcp.json")).unwrap();
        assert!(mcp.contains("linear"));
        assert!(!mcp.contains("mcpvault"));
        assert!(!mcp.contains("doctrack-mcp"));

        // .doctrack/.gitignore gets `.cache/`
        let gi = fs::read_to_string(fx.root.join(".doctrack/.gitignore")).unwrap();
        assert!(gi.lines().any(|l| l.trim() == ".cache/"));

        // Frontmatter tag and version updated, prose left untouched
        let proj = fs::read_to_string(fx.root.join(".doctrack/_project.md")).unwrap();
        assert!(proj.contains("doctrack_version: \"4.1.0\""));
        assert!(proj.contains("- doctrack/audience/agent"));
        assert!(proj.contains("Prose mentions doctrack/audience/claude explicitly."));

        // Idempotent second run
        let out2 = fx.run(&["migrate", "--json"]);
        assert!(out2.status.success());
        let j2: serde_json::Value = serde_json::from_str(&stdout(&out2)).unwrap();
        assert_eq!(j2["instruction_case"], "both_with_import");
    }
}

#[test]
fn install_skill_writes_embedded_files_and_protects_symlinks() {
    let fx = Fixture::new("install-skill");
    let out = fx.run(&["--json", "install-skill"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(j["scope"], "project");
    assert_eq!(j["skipped_symlink"], false);
    let written = j["files_written"].as_array().unwrap();
    assert_eq!(written.len(), 8);

    let skill_dir = fx.root.join(".agents/skills/doctrack");
    let repo_skill_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills/doctrack");
    for rel in [
        "SKILL.md",
        "references/harness-integration.md",
        "references/init-workflow.md",
        "references/migrations.md",
        "references/reconcile.md",
        "references/resolve.md",
        "references/templates.md",
        "references/writing.md",
    ] {
        let installed = fs::read_to_string(skill_dir.join(rel)).unwrap();
        let source = fs::read_to_string(repo_skill_dir.join(rel)).unwrap();
        assert_eq!(installed, source, "embedded {rel} differs from disk");
    }

    // Custom --dir
    let custom = fx.root.join("custom-skill-dir");
    let custom_out = fx.run(&["--json", "install-skill", "--dir", custom.to_str().unwrap()]);
    assert!(custom_out.status.success(), "{}", stderr(&custom_out));
    let cj: serde_json::Value = serde_json::from_str(&stdout(&custom_out)).unwrap();
    assert_eq!(cj["scope"], "custom");
    assert!(custom.join("SKILL.md").exists());

    // Symlink protection (Unix)
    #[cfg(unix)]
    {
        let fx_sym = Fixture::new("install-skill-symlink");
        let symlink_target = fx_sym.root.join("real-skills");
        fs::create_dir_all(&symlink_target).unwrap();
        let marker = symlink_target.join("SKILL.md");
        fs::write(&marker, "DO NOT OVERWRITE").unwrap();

        let agents_skills = fx_sym.root.join(".agents/skills");
        fs::create_dir_all(&agents_skills).unwrap();
        std::os::unix::fs::symlink(&symlink_target, agents_skills.join("doctrack")).unwrap();

        let skip_out = fx_sym.run(&["--json", "install-skill"]);
        assert!(skip_out.status.success(), "{}", stderr(&skip_out));
        let sj: serde_json::Value = serde_json::from_str(&stdout(&skip_out)).unwrap();
        assert_eq!(sj["skipped_symlink"], true);
        assert_eq!(sj["files_written"].as_array().unwrap().len(), 0);
        assert_eq!(fs::read_to_string(&marker).unwrap(), "DO NOT OVERWRITE");

        let force_out = fx_sym.run(&["--json", "install-skill", "--force"]);
        assert!(force_out.status.success(), "{}", stderr(&force_out));
        let fj: serde_json::Value = serde_json::from_str(&stdout(&force_out)).unwrap();
        assert_eq!(fj["skipped_symlink"], false);
        assert_eq!(fj["files_written"].as_array().unwrap().len(), 8);
        assert!(
            !fs::symlink_metadata(agents_skills.join("doctrack"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&marker).unwrap(), "DO NOT OVERWRITE");
    }
}

#[test]
fn migrate_check_and_two_phase_flags_and_coverage_notice() {
    let fx = Fixture::new("migrate-two-phase");
    let today = today_utc();
    fx.write("src/auth.rs", "pub fn login() -> bool { true }\n");
    fx.write(
        ".mcp.json",
        r#"{"mcpServers": {"doctrack": {"command": "doctrack-mcp"}}}"#,
    );
    fx.write(
        ".claude/settings.json",
        r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "doctrack-mcp --coverage"}]}]}}"#,
    );
    fx.write("CLAUDE.md", "# Doctrack\n\nLegacy instructions.\n");
    fx.note(".gitignore", ".obsidian/\n");
    fx.note(
        "_project.md",
        &format!(
            "---\nproject: demo\ntype: index\ndoctrack_version: \"3.0.0\"\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Demo\n\n- [[features/auth|Auth]]\n"
        ),
    );
    fx.note(
        "features/auth.md",
        &format!(
            "---\nfeature: auth\ntype: feature\ndoctrack_version: \"3.0.0\"\nfiles:\n  - src/auth.rs\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Auth\n\nHandles `login`.\n\nLink: [[_project|Demo]].\n"
        ),
    );

    // 1. Coverage reports migration_notices
    let cov = fx.run(&["coverage"]);
    assert!(cov.status.success(), "{}", stderr(&cov));
    assert!(stdout(&cov).contains("Migration needed:"));
    let cov_json_out = fx.run(&["--json", "coverage"]);
    let cov_json: serde_json::Value = serde_json::from_str(&stdout(&cov_json_out)).unwrap();
    assert!(!cov_json["migration_notices"].as_array().unwrap().is_empty());

    // 2. --check exits 1 without mutating files
    let chk1 = fx.run(&["migrate", "--check"]);
    assert_eq!(chk1.status.code(), Some(1));
    assert!(fx.root.join(".mcp.json").exists());
    assert!(
        fx.root
            .join(".doctrack/features/auth.md")
            .read_to_string()
            .unwrap()
            .contains("doctrack/audience/claude")
    );

    // 3. --harness-only updates AGENTS.md/CLAUDE.md/.mcp.json/hooks/.gitignore without touching notes
    let harness = fx.run(&["--json", "migrate", "--harness-only"]);
    assert!(harness.status.success(), "{}", stderr(&harness));
    let hj: serde_json::Value = serde_json::from_str(&stdout(&harness)).unwrap();
    assert_eq!(hj["scope"], "harness_only");
    assert!(!fx.root.join(".mcp.json").exists());
    assert!(fx.root.join("AGENTS.md").exists());
    assert_eq!(
        fx.root.join("CLAUDE.md").read_to_string().unwrap(),
        "@AGENTS.md\n"
    );
    assert!(
        fx.root
            .join(".doctrack/.gitignore")
            .read_to_string()
            .unwrap()
            .contains(".cache/")
    );
    let note_after_harness = fx
        .root
        .join(".doctrack/features/auth.md")
        .read_to_string()
        .unwrap();
    assert!(note_after_harness.contains("doctrack/audience/claude"));
    assert!(note_after_harness.contains("doctrack_version: \"3.0.0\""));

    // --check --harness-only is now clean (exit 0), while full/--vault-only still exit 1
    assert_eq!(
        fx.run(&["migrate", "--check", "--harness-only"])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        fx.run(&["migrate", "--check", "--vault-only"])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(fx.run(&["migrate", "--check"]).status.code(), Some(1));

    // 4. --vault-only sweeps frontmatter tags and doctrack_version
    let vault = fx.run(&["--json", "migrate", "--vault-only"]);
    assert!(vault.status.success(), "{}", stderr(&vault));
    let vj: serde_json::Value = serde_json::from_str(&stdout(&vault)).unwrap();
    assert_eq!(vj["scope"], "vault_only");
    assert!(vj.get("instruction_case").is_none());

    let note_after_vault = fx
        .root
        .join(".doctrack/features/auth.md")
        .read_to_string()
        .unwrap();
    assert!(note_after_vault.contains("doctrack/audience/agent"));
    assert!(!note_after_vault.contains("doctrack/audience/claude"));
    assert!(note_after_vault.contains("doctrack_version: \"4.1.0\""));

    // Everything is now clean: --check exits 0 and coverage has no migration_notices
    assert_eq!(fx.run(&["migrate", "--check"]).status.code(), Some(0));
    let cov_clean: serde_json::Value =
        serde_json::from_str(&stdout(&fx.run(&["--json", "coverage"]))).unwrap();
    assert!(cov_clean.get("migration_notices").is_none());
}

#[test]
fn real_git_merge_with_doctrack_merge_driver() {
    let fx = Fixture::new("git-merge-driver");
    let bin_path = PathBuf::from(env!("CARGO_BIN_EXE_doctrack"));
    let bin_dir = bin_path.parent().unwrap();
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let joined_path = {
        let mut paths = vec![bin_dir.to_path_buf()];
        paths.extend(std::env::split_paths(&old_path));
        std::env::join_paths(paths).unwrap()
    };

    let git = |args: &[&str]| -> Output {
        Command::new("git")
            .args(args)
            .current_dir(&fx.root)
            .env("PATH", &joined_path)
            .env("DOCTRACK_ROOT", &fx.root)
            .output()
            .unwrap()
    };

    assert!(git(&["init"]).status.success());
    assert!(git(&["checkout", "-B", "main"]).status.success());
    assert!(
        git(&["config", "user.name", "Doctrack Test"])
            .status
            .success()
    );
    assert!(
        git(&["config", "user.email", "test@doctrack.local"])
            .status
            .success()
    );

    fx.write("src/a.rs", "pub fn a() {}\n");
    fx.write("src/b.rs", "pub fn b() {}\n");
    fx.write("src/c.rs", "pub fn c() {}\n");
    fx.write("src/d.rs", "pub fn d() {}\n");
    fx.write(
        "AGENTS.md",
        "<!-- doctrack:start -->\n## Doctrack\n<!-- doctrack:end -->\n",
    );
    fx.write("CLAUDE.md", "@AGENTS.md\n");
    fx.note(
        "_project.md",
        "---\nproject: demo\ntype: index\ndoctrack_version: \"3.0.0\"\nlast_updated: \"2026-12-01\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Demo\n\n- [[features/auth|Auth]]\n",
    );
    fx.note(
        "features/auth.md",
        "---\nfeature: auth\ntype: feature\ndoctrack_version: \"3.0.0\"\nfiles:\n  - src/a.rs\n  - src/b.rs\nlast_updated: \"2026-12-01\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Auth\n\n## Overview\n\nBase overview.\n\n## Details\n\nBase details.\n\nLink: [[_project|Demo]].\n",
    );
    assert!(git(&["add", "-A"]).status.success());
    assert!(git(&["commit", "-m", "Initial v3 commit"]).status.success());

    // Branch outdated feature off v3 base
    assert!(git(&["checkout", "-b", "feature"]).status.success());
    fx.note(
        "features/auth.md",
        "---\nfeature: auth\ntype: feature\ndoctrack_version: \"3.0.0\"\nfiles:\n  - src/a.rs\n  - src/b.rs\n  - src/d.rs\nlast_updated: \"2026-12-10\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/claude\n---\n# Auth\n\n## Overview\n\nBase overview.\n\n## Details\n\nUpdated details on feature branch (`d`).\n\nLink: [[_project|Demo]].\n",
    );
    assert!(git(&["add", "-A"]).status.success());
    assert!(
        git(&["commit", "-m", "Feature updates auth docs on v3"])
            .status
            .success()
    );

    // Back on main: wire git hooks + merge driver + migrate to v4 + update Overview & files
    assert!(git(&["checkout", "main"]).status.success());
    let hooks_out = fx.run(&["setup-hooks", "git"]);
    assert!(hooks_out.status.success(), "{}", stderr(&hooks_out));
    assert!(fx.root.join(".git/hooks/pre-commit").exists());
    assert!(fx.root.join(".git/hooks/pre-merge-commit").exists());
    assert_eq!(
        fs::read_to_string(fx.root.join(".doctrack/.gitattributes")).unwrap(),
        "*.md merge=doctrack\n"
    );
    let drv = git(&["config", "--local", "--get", "merge.doctrack.driver"]);
    assert_eq!(
        stdout(&drv).trim(),
        "if command -v doctrack >/dev/null 2>&1; then doctrack merge-driver %O %A %B %P; else git merge-file %A %O %B; fi"
    );

    assert!(fx.run(&["migrate"]).status.success());
    fx.note(
        "features/auth.md",
        "---\nfeature: auth\ntype: feature\ndoctrack_version: \"4.0.0\"\nfiles:\n  - src/a.rs\n  - src/b.rs\n  - src/c.rs\nlast_updated: \"2026-12-09\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Auth\n\n## Overview\n\nUpdated overview on main (`c`).\n\n## Details\n\nBase details.\n\nLink: [[_project|Demo]].\n",
    );
    assert!(git(&["add", "-A"]).status.success());
    assert!(
        git(&["commit", "-m", "Migrate main to v4 and update overview"])
            .status
            .success()
    );

    // Merge outdated v3 branch into migrated v4 main -> clean automatic semantic merge!
    let merge_res = git(&["merge", "--no-edit", "feature"]);
    assert!(
        merge_res.status.success(),
        "expected clean merge:\nstdout:\n{}\nstderr:\n{}",
        stdout(&merge_res),
        stderr(&merge_res)
    );

    let merged_auth = fx
        .root
        .join(".doctrack/features/auth.md")
        .read_to_string()
        .unwrap();
    assert!(merged_auth.contains("doctrack_version: \"4.0.0\""));
    assert!(merged_auth.contains("last_updated: \"2026-12-10\""));
    assert!(merged_auth.contains("doctrack/audience/agent"));
    assert!(!merged_auth.contains("doctrack/audience/claude"));
    assert!(merged_auth.contains("src/c.rs"));
    assert!(merged_auth.contains("src/d.rs"));
    assert!(merged_auth.contains("Updated overview on main (`c`)."));
    assert!(merged_auth.contains("Updated details on feature branch (`d`)."));

    // Overlapping body edits: the merge completes, frontmatter stays clean,
    // and the body keeps both versions in a conflict block, never markers.
    assert!(git(&["checkout", "-b", "conflict-branch"]).status.success());
    let conflict_theirs = merged_auth.replace(
        "Updated overview on main (`c`).",
        "Conflicting overview from branch.",
    );
    fx.note("features/auth.md", &conflict_theirs);
    assert!(
        git(&["commit", "-am", "Conflict branch overview edit"])
            .status
            .success()
    );

    assert!(git(&["checkout", "main"]).status.success());
    let conflict_ours = merged_auth
        .replace(
            "Updated overview on main (`c`).",
            "Conflicting overview from main.",
        )
        .replace("2026-12-10", "2026-12-11");
    fx.note("features/auth.md", &conflict_ours);
    assert!(
        git(&["commit", "-am", "Main overview edit"])
            .status
            .success()
    );

    let merge_conflict = git(&["merge", "--no-edit", "conflict-branch"]);
    assert!(
        merge_conflict.status.success(),
        "{}",
        stderr(&merge_conflict)
    );
    let conflicted_auth = fx
        .root
        .join(".doctrack/features/auth.md")
        .read_to_string()
        .unwrap();
    assert!(conflicted_auth.contains("last_updated: \"2026-12-11\""));
    assert!(!conflicted_auth.contains("<<<<<<<"));
    assert!(conflicted_auth.contains("<!-- doctrack:conflict id="));
    assert!(conflicted_auth.contains("Conflicting overview from main."));
    assert!(conflicted_auth.contains("Conflicting overview from branch."));
    let blocks = dt_index::conflict::parse_conflict_blocks(&conflicted_auth);
    assert_eq!(blocks.len(), 1);
    assert!(
        fx.root
            .join(format!(".doctrack/.conflicts/{}.json", blocks[0].id))
            .exists()
    );
}

#[test]
fn cache_status_and_clear_lifecycle() {
    let fx = Fixture::new("cli-cache");
    let today = today_utc();
    let src = fx.write("src/mod.rs", "pub fn cache_probe() {}\n");
    fx.write(
        "AGENTS.md",
        "<!-- doctrack:start -->\n## Doctrack\n<!-- doctrack:end -->\n",
    );
    fx.note(
        "_project.md",
        &format!(
            "---\nproject: demo\ntype: index\ndoctrack_version: \"4.0.0\"\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Demo\n\n- [[features/cache|Cache]]\n"
        ),
    );
    fx.note(
        "features/cache.md",
        &format!(
            "---\nfeature: cache\ntype: feature\ndoctrack_version: \"4.0.0\"\nfiles:\n  - src/mod.rs\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Cache\n\nUses `cache_probe`.\n\nLink: [[_project|Demo]].\n"
        ),
    );

    // Initially no cache exists
    let st0 = fx.run(&["--json", "cache"]);
    assert!(st0.status.success(), "{}", stderr(&st0));
    let j0: serde_json::Value = serde_json::from_str(&stdout(&st0)).unwrap();
    assert_eq!(j0["vault_exists"], true);
    assert_eq!(j0["status"]["exists"], false);

    // Populate cache via coverage
    let cov = fx.run(&["coverage"]);
    assert!(cov.status.success(), "{}", stderr(&cov));

    let st1 = fx.run(&["--json", "cache", "status"]);
    assert!(st1.status.success(), "{}", stderr(&st1));
    let j1: serde_json::Value = serde_json::from_str(&stdout(&st1)).unwrap();
    assert_eq!(j1["status"]["exists"], true);
    assert_eq!(j1["status"]["valid"], true);
    assert_eq!(j1["status"]["cached_files"], 1);
    assert_eq!(j1["status"]["fresh_files"], 1);
    assert_eq!(j1["status"]["stale_files"], 0);
    assert!(j1["status"]["size_bytes"].as_u64().unwrap() > 0);

    // Modify source file -> status detects staleness without parsing
    fs::write(&src, "pub fn cache_probe_modified() {}\n").unwrap();
    let st2 = fx.run(&["--json", "cache", "status"]);
    let j2: serde_json::Value = serde_json::from_str(&stdout(&st2)).unwrap();
    assert_eq!(j2["status"]["stale_files"], 1);
    assert_eq!(j2["status"]["fresh_files"], 0);

    // Clear cache
    let clr1 = fx.run(&["--json", "cache", "clear"]);
    assert!(clr1.status.success(), "{}", stderr(&clr1));
    let c1: serde_json::Value = serde_json::from_str(&stdout(&clr1)).unwrap();
    assert_eq!(c1["result"]["removed"], true);
    assert!(c1["result"]["bytes_freed"].as_u64().unwrap() > 0);
    assert!(!fx.root.join(".doctrack/.cache").exists());

    // Second clear is idempotent
    let clr2 = fx.run(&["--json", "cache", "clear"]);
    assert!(clr2.status.success());
    let c2: serde_json::Value = serde_json::from_str(&stdout(&clr2)).unwrap();
    assert_eq!(c2["result"]["removed"], false);
    assert_eq!(c2["result"]["bytes_freed"], 0);
}

#[test]
fn update_check_notice_in_coverage_and_skill_drift_and_update_check_cmd() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    struct MockReleaseServer {
        addr: std::net::SocketAddr,
        tag: Arc<Mutex<String>>,
        stop: Arc<AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl MockReleaseServer {
        fn start(initial_tag: &str) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let tag = Arc::new(Mutex::new(initial_tag.to_string()));
            let stop = Arc::new(AtomicBool::new(false));
            let tag_c = Arc::clone(&tag);
            let stop_c = Arc::clone(&stop);

            let handle = std::thread::spawn(move || {
                while !stop_c.load(Ordering::Relaxed) {
                    let Ok((mut stream, _)) = listener.accept() else {
                        break;
                    };
                    if stop_c.load(Ordering::Relaxed) {
                        break;
                    }
                    let mut buf = [0u8; 2048];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let mut parts = first_line.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");
                    let current_tag = tag_c.lock().unwrap().clone();

                    if path.starts_with("/releases/latest") {
                        let resp = format!(
                            "HTTP/1.1 302 Found\r\nLocation: http://{addr}/releases/tag/{current_tag}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    } else if path.starts_with("/releases/tag/") {
                        if method == "HEAD" {
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n",
                            );
                        } else {
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                            );
                        }
                    } else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                    let _ = stream.flush();
                }
            });

            Self {
                addr,
                tag,
                stop,
                handle: Some(handle),
            }
        }

        fn set_tag(&self, next: &str) {
            *self.tag.lock().unwrap() = next.to_string();
        }

        fn base_url(&self) -> String {
            format!("http://{}/releases", self.addr)
        }
    }

    impl Drop for MockReleaseServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            let _ = TcpStream::connect(self.addr);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    let fx = Fixture::new("update-check");
    let today = today_utc();
    fx.write("src/lib.rs", "pub fn demo() {}\n");
    fx.write(
        "AGENTS.md",
        "<!-- doctrack:start -->\n## Doctrack\n<!-- doctrack:end -->\n",
    );
    fx.note(
        "_project.md",
        &format!(
            "---\nproject: demo\ntype: index\ndoctrack_version: \"4.0.0\"\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Demo\n\n- [[features/demo|Demo]]\n"
        ),
    );
    fx.note(
        "features/demo.md",
        &format!(
            "---\nfeature: demo\ntype: feature\ndoctrack_version: \"4.0.0\"\nfiles:\n  - src/lib.rs\nlast_updated: \"{today}\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Demo\n\nUses `demo`.\n\nLink: [[_project|Demo]].\n"
        ),
    );

    let cache_file = fx.root.join("cache/update-check.json");
    let cache_str = cache_file.to_string_lossy().to_string();

    let server = MockReleaseServer::start("v9.9.9");
    let base_url = server.base_url();

    // 1. Live cached check via `coverage --json` + text output
    let cov = fx.run_with_env(
        &["--json", "coverage"],
        &[
            ("DOCTRACK_RELEASE_BASE_URL", Some(&base_url)),
            ("DOCTRACK_UPDATE_CHECK_CACHE", Some(&cache_str)),
            ("DOCTRACK_NO_UPDATE_CHECK", None),
            ("CI", None),
        ],
    );
    assert!(cov.status.success(), "{}", stderr(&cov));
    let cj: serde_json::Value = serde_json::from_str(&stdout(&cov)).unwrap();
    assert_eq!(cj["update_available"]["latest_version"], "9.9.9");
    let flow = cj["update_available"]["recommended_flow"]
        .as_array()
        .unwrap();
    assert!(flow.iter().any(|v| v == "doctrack update"));
    assert!(
        flow.iter()
            .any(|v| v.as_str().unwrap().contains("install-skill"))
    );
    assert!(
        flow.iter()
            .any(|v| v.as_str().unwrap().contains("migrate --check"))
    );
    assert!(flow.iter().any(|v| v == "doctrack validate --all --strict"));

    // 2. Shut down server; `coverage` reuses 24h TTL cache cleanly without network
    drop(server);
    let cov_cached = fx.run_with_env(
        &["coverage"],
        &[
            ("DOCTRACK_RELEASE_BASE_URL", Some("http://127.0.0.1:9/dead")),
            ("DOCTRACK_UPDATE_CHECK_CACHE", Some(&cache_str)),
            ("DOCTRACK_NO_UPDATE_CHECK", None),
            ("CI", None),
        ],
    );
    assert!(cov_cached.status.success(), "{}", stderr(&cov_cached));
    let text = stdout(&cov_cached);
    assert!(text.contains("Update available:"));
    assert!(text.contains("Recommended upgrade flow:"));

    // 3. Opt-out suppresses `update_available`
    let cov_disabled = fx.run_with_env(
        &["--json", "coverage"],
        &[
            ("DOCTRACK_UPDATE_CHECK_CACHE", Some(&cache_str)),
            ("DOCTRACK_NO_UPDATE_CHECK", Some("1")),
        ],
    );
    assert!(cov_disabled.status.success());
    let dj: serde_json::Value = serde_json::from_str(&stdout(&cov_disabled)).unwrap();
    assert!(dj.get("update_available").is_none());

    // 4. Outdated project-local SKILL.md triggers `skill_outdated`
    fx.write(
        ".agents/skills/doctrack/SKILL.md",
        "---\nname: doctrack\ndescription: demo\nmetadata:\n  version: \"4.0.0\"\n---\n# Skill\n",
    );
    let cov_drift = fx.run_with_env(
        &["--json", "coverage"],
        &[
            ("DOCTRACK_UPDATE_CHECK_CACHE", Some(&cache_str)),
            ("DOCTRACK_NO_UPDATE_CHECK", Some("1")),
        ],
    );
    assert!(cov_drift.status.success());
    let sj: serde_json::Value = serde_json::from_str(&stdout(&cov_drift)).unwrap();
    assert_eq!(sj["skill_outdated"]["installed_version"], "4.0.0");
    assert_eq!(
        sj["skill_outdated"]["fix_command"],
        "doctrack install-skill"
    );

    // 5. `doctrack update --check` exit codes (1 when update available, 0 when current)
    let server2 = MockReleaseServer::start("v9.9.9");
    let base2 = server2.base_url();
    let chk_new = fx.run_with_env(
        &["--json", "update", "--check"],
        &[
            ("DOCTRACK_RELEASE_BASE_URL", Some(&base2)),
            ("DOCTRACK_UPDATE_CHECK_CACHE", Some(&cache_str)),
        ],
    );
    assert_eq!(chk_new.status.code(), Some(1), "{}", stderr(&chk_new));
    let u1: serde_json::Value = serde_json::from_str(&stdout(&chk_new)).unwrap();
    assert_eq!(u1["update_available"], true);

    server2.set_tag(&format!("v{}", env!("CARGO_PKG_VERSION")));
    let chk_cur = fx.run_with_env(
        &["--json", "update", "--check"],
        &[
            ("DOCTRACK_RELEASE_BASE_URL", Some(&base2)),
            ("DOCTRACK_UPDATE_CHECK_CACHE", Some(&cache_str)),
        ],
    );
    assert_eq!(chk_cur.status.code(), Some(0), "{}", stderr(&chk_cur));
    let u2: serde_json::Value = serde_json::from_str(&stdout(&chk_cur)).unwrap();
    assert_eq!(u2["update_available"], false);
}

trait ReadExt {
    fn read_to_string(&self) -> std::io::Result<String>;
}

impl ReadExt for Path {
    fn read_to_string(&self) -> std::io::Result<String> {
        fs::read_to_string(self)
    }
}

/// `PATH` built from the current one minus every directory holding a `doctrack`
/// binary, so generated hooks see an environment where doctrack is not installed.
#[cfg(unix)]
fn path_without_doctrack() -> std::ffi::OsString {
    let old = std::env::var_os("PATH").unwrap_or_default();
    let kept: Vec<PathBuf> = std::env::split_paths(&old)
        .filter(|dir| !dir.join("doctrack").exists())
        .collect();
    std::env::join_paths(kept).unwrap()
}

#[cfg(unix)]
fn path_with_doctrack() -> std::ffi::OsString {
    let bin_dir = PathBuf::from(env!("CARGO_BIN_EXE_doctrack"))
        .parent()
        .unwrap()
        .to_path_buf();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&path_without_doctrack()));
    std::env::join_paths(paths).unwrap()
}

/// Run a generated hook command through `sh -c` from the fixture root, feeding `stdin`.
#[cfg(unix)]
fn run_hook_cmd(
    root: &Path,
    command: &str,
    stdin: &str,
    path: &std::ffi::OsStr,
    extra_env: &[(&str, &str)],
) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(command)
        .current_dir(root)
        .env("PATH", path)
        .env("DOCTRACK_NO_UPDATE_CHECK", "1")
        .env_remove("DOCTRACK_ROOT")
        .env_remove("CLAUDE_PROJECT_DIR")
        .env_remove("CLAUDE_ENV_FILE")
        .env_remove("DOCTRACK_VERSION")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

/// Every `"command"` string in a harness hooks JSON file.
fn hook_commands(path: &Path) -> Vec<String> {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(map) => {
                for (k, val) in map {
                    if k == "command"
                        && let Some(s) = val.as_str()
                    {
                        out.push(s.to_string());
                    } else {
                        walk(val, out);
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|i| walk(i, out)),
            _ => {}
        }
    }
    let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let mut out = Vec::new();
    walk(&json, &mut out);
    out
}

const HARNESS_HOOK_FILES: &[&str] = &[
    ".claude/settings.json",
    ".gemini/settings.json",
    ".cursor/hooks.json",
    ".codex/hooks.json",
    ".github/hooks/doctrack.json",
];

#[cfg(unix)]
#[test]
fn generated_hooks_skip_cleanly_when_doctrack_is_missing() {
    let fx = Fixture::new("hooks-missing-bin");
    fx.note(
        "features/auth.md",
        "---\nfeature: auth\ntype: feature\ndoctrack_version: \"4.0.0\"\nfiles: []\nlast_updated: \"2026-12-01\"\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Auth\n\n## Overview\n\nNotes.\n",
    );
    let git = |args: &[&str]| -> Output {
        Command::new("git")
            .args(args)
            .current_dir(&fx.root)
            .output()
            .unwrap()
    };
    assert!(git(&["init", "-q"]).status.success());

    for target in ["claude", "gemini", "cursor", "codex", "copilot", "git"] {
        let out = fx.run(&["setup-hooks", target]);
        assert!(out.status.success(), "{target}: {}", stderr(&out));
    }

    let missing = path_without_doctrack();
    let present = path_with_doctrack();
    let edit_payload = r#"{"tool_input":{"file_path":".doctrack/features/auth.md"}}"#;

    let mut checked = 0;
    for file in HARNESS_HOOK_FILES {
        let commands = hook_commands(&fx.root.join(file));
        assert!(!commands.is_empty(), "{file} has no hook commands");
        for command in commands {
            assert!(
                command.contains("command -v doctrack >/dev/null 2>&1"),
                "{file}: hook is not guarded: {command}"
            );
            let out = run_hook_cmd(&fx.root, &command, edit_payload, &missing, &[]);
            assert!(
                out.status.success(),
                "{file}: hook failed without doctrack: {command}\n{}",
                stderr(&out)
            );
            assert!(
                stderr(&out).is_empty() && stdout(&out).is_empty(),
                "{file}: hook was not silent without doctrack: {command}\nstdout: {}\nstderr: {}",
                stdout(&out),
                stderr(&out)
            );

            // With doctrack installed, the same hook still does its job.
            let out = run_hook_cmd(&fx.root, &command, edit_payload, &present, &[]);
            assert!(out.status.success(), "{file}: {command}\n{}", stderr(&out));
            if command.contains("doctrack coverage") {
                assert!(
                    !stdout(&out).trim().is_empty(),
                    "{file}: coverage printed nothing with doctrack present"
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 9);

    // Git pre-commit / pre-merge-commit with a staged vault change and no doctrack.
    assert!(git(&["add", "-A"]).status.success());
    for hook in ["pre-commit", "pre-merge-commit"] {
        let script = fs::read_to_string(fx.root.join(".git/hooks").join(hook)).unwrap();
        assert!(script.contains("command -v doctrack >/dev/null 2>&1"));
        let out = run_hook_cmd(
            &fx.root,
            &format!("sh .git/hooks/{hook}"),
            "",
            &missing,
            &[],
        );
        assert!(out.status.success(), "{hook}: {}", stderr(&out));
        assert!(stderr(&out).is_empty(), "{hook}: {}", stderr(&out));
    }

    // Merge driver falls back to `git merge-file` when doctrack is missing.
    let drv = git(&["config", "--local", "--get", "merge.doctrack.driver"]);
    let driver = stdout(&drv).trim().to_string();
    assert!(driver.contains("command -v doctrack"), "{driver}");
    assert!(driver.contains("git merge-file %A %O %B"), "{driver}");
    let base = fx.write("m/base.md", "a\nb\nc\n");
    let ours = fx.write("m/ours.md", "A\nb\nc\n");
    let theirs = fx.write("m/theirs.md", "a\nb\nC\n");
    let expanded = driver
        .replace("%O", &format!("'{}'", base.display()))
        .replace("%A", &format!("'{}'", ours.display()))
        .replace("%B", &format!("'{}'", theirs.display()))
        .replace("%P", "'.doctrack/x.md'");
    let out = run_hook_cmd(&fx.root, &expanded, "", &missing, &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(&ours).unwrap(), "A\nb\nC\n");
}

#[cfg(unix)]
#[test]
fn setup_hooks_install_script_writes_and_wires_session_installer() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new("hooks-install-script");
    fx.note(
        "_project.md",
        "---\nproject: demo\ntype: index\ndoctrack_version: \"4.0.0\"\nlast_updated: \"2026-12-01\"\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Demo\n",
    );

    let bad = fx.run(&["setup-hooks", "claude", "--bogus"]);
    assert_eq!(bad.status.code(), Some(2));

    let out = fx.run(&["--json", "setup-hooks", "claude", "--install-script"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    let installed = report["installed"].as_array().unwrap();
    assert!(
        installed
            .iter()
            .any(|h| h["target"] == "session-start-script"
                && h["path"] == ".doctrack/hooks/session-start.sh"
                && h["action"] == "created")
    );
    assert!(
        report["notes"]
            .to_string()
            .contains("DOCTRACK_SKIP_INSTALL")
    );

    let script_path = fx.root.join(".doctrack/hooks/session-start.sh");
    let script = fs::read_to_string(&script_path).unwrap();
    assert!(script.starts_with("#!/bin/sh"));
    assert!(script.contains("install.sh"));
    let pinned_tag = format!("v{}", env!("CARGO_PKG_VERSION"));
    assert!(
        script.contains(&format!("version=\"${{DOCTRACK_VERSION:-{pinned_tag}}}\"")),
        "script must pin the generating version: {script}"
    );
    assert!(!script.contains("@DOCTRACK_TAG@"));
    let mode = fs::metadata(&script_path).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "script must be executable");

    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fx.root.join(".claude/settings.json")).unwrap())
            .unwrap();
    let session = &settings["hooks"]["SessionStart"][0]["hooks"][0];
    assert!(
        session["command"]
            .as_str()
            .unwrap()
            .contains(".doctrack/hooks/session-start.sh")
    );
    assert_eq!(session["timeout"], 300);
    assert_eq!(
        settings["hooks"]["SessionStart"].as_array().unwrap().len(),
        1
    );

    // Re-running without the flag keeps the installer wired and the script untouched;
    // re-running with it reports `unchanged`.
    assert!(fx.run(&["setup-hooks", "claude"]).status.success());
    let commands = hook_commands(&fx.root.join(".claude/settings.json"));
    assert!(commands.iter().any(|c| c.contains("session-start.sh")));
    let again = fx.run(&["--json", "setup-hooks", "claude", "--install-script"]);
    assert!(stdout(&again).contains("\"unchanged\""));

    // Other session-capable harnesses get wired to the script too.
    for target in ["gemini", "codex", "copilot"] {
        assert!(fx.run(&["setup-hooks", target]).status.success());
    }
    for file in &HARNESS_HOOK_FILES[1..] {
        if *file == ".cursor/hooks.json" {
            continue;
        }
        let commands = hook_commands(&fx.root.join(file));
        assert!(
            commands.iter().any(|c| c.contains("session-start.sh")),
            "{file}: {commands:?}"
        );
    }

    let session_cmd = session["command"].as_str().unwrap().to_string();
    let missing = path_without_doctrack();

    // Opted out of installing, no doctrack: silent success.
    let out = run_hook_cmd(
        &fx.root,
        &session_cmd,
        "",
        &missing,
        &[("DOCTRACK_SKIP_INSTALL", "1")],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).is_empty() && stderr(&out).is_empty());

    // doctrack already present: no install, coverage runs.
    let out = run_hook_cmd(&fx.root, &session_cmd, "", &path_with_doctrack(), &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!stdout(&out).trim().is_empty());
    assert!(!stderr(&out).contains("installing"));

    if !missing_has("curl", &missing) && !missing_has("wget", &missing) {
        return;
    }

    // Installer unreachable: logs to stderr, still exits 0, prints nothing to stdout.
    let out = run_hook_cmd(
        &fx.root,
        &session_cmd,
        "",
        &missing,
        &[
            (
                "DOCTRACK_INSTALL_URL",
                "file:///nonexistent/doctrack-install.sh",
            ),
            (
                "DOCTRACK_INSTALL_DIR",
                &fx.root.join("bin").display().to_string(),
            ),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).is_empty(), "{}", stdout(&out));
    assert!(stderr(&out).contains("install failed"), "{}", stderr(&out));

    // Successful install via a stub installer: binary lands in the install dir,
    // is used for coverage in the same run, and PATH is persisted to CLAUDE_ENV_FILE.
    let stub_installer = fx.write(
        "stub/install.sh",
        "#!/bin/sh\nset -e\nfor a in \"$@\"; do echo \"arg:$a\" >&2; done\necho \"version:${DOCTRACK_VERSION:-}\" >&2\nmkdir -p \"$DOCTRACK_INSTALL_DIR\"\nprintf '#!/bin/sh\\necho stub-doctrack \"$@\"\\n' > \"$DOCTRACK_INSTALL_DIR/doctrack\"\nchmod +x \"$DOCTRACK_INSTALL_DIR/doctrack\"\n",
    );
    let bin_dir = fx.root.join("bin");
    let env_file = fx.root.join("claude.env");
    let url = format!("file://{}", stub_installer.display());
    let out = run_hook_cmd(
        &fx.root,
        &session_cmd,
        "",
        &missing,
        &[
            ("DOCTRACK_INSTALL_URL", &url),
            ("DOCTRACK_INSTALL_DIR", &bin_dir.display().to_string()),
            ("CLAUDE_ENV_FILE", &env_file.display().to_string()),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(bin_dir.join("doctrack").exists());
    assert!(
        stderr(&out).contains("arg:--binaries-only"),
        "{}",
        stderr(&out)
    );
    assert!(
        stderr(&out).contains(&format!("version:{pinned_tag}\n")),
        "installer must receive the pinned version: {}",
        stderr(&out)
    );
    assert_eq!(stdout(&out).trim(), "stub-doctrack coverage");
    let env = fs::read_to_string(&env_file).unwrap();
    assert!(
        env.contains(&format!("export PATH=\"{}:$PATH\"", bin_dir.display())),
        "{env}"
    );

    // DOCTRACK_VERSION still overrides the pinned tag.
    fs::remove_dir_all(&bin_dir).unwrap();
    let out = run_hook_cmd(
        &fx.root,
        &session_cmd,
        "",
        &missing,
        &[
            ("DOCTRACK_INSTALL_URL", &url),
            ("DOCTRACK_INSTALL_DIR", &bin_dir.display().to_string()),
            ("DOCTRACK_VERSION", "v9.9.9"),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("version:v9.9.9\n"),
        "{}",
        stderr(&out)
    );
}

#[cfg(unix)]
fn missing_has(tool: &str, path: &std::ffi::OsStr) -> bool {
    std::env::split_paths(path).any(|d| d.join(tool).exists())
}

#[cfg(unix)]
fn json_out(out: &Output) -> serde_json::Value {
    assert!(out.status.success(), "{}", stderr(out));
    serde_json::from_str(&stdout(out)).unwrap()
}

#[cfg(unix)]
fn assert_claude_link(base: &Path) {
    let link = base.join(".claude/skills/doctrack");
    let meta = fs::symlink_metadata(&link).expect("claude link exists");
    assert!(
        meta.file_type().is_symlink(),
        "{} must be a symlink",
        link.display()
    );
    assert_eq!(
        fs::read_link(&link).unwrap(),
        PathBuf::from("../../.agents/skills/doctrack"),
        "link must be relative so it survives clones"
    );
    assert_eq!(
        fs::read_to_string(link.join("SKILL.md")).unwrap(),
        fs::read_to_string(base.join(".agents/skills/doctrack/SKILL.md")).unwrap()
    );
}

#[cfg(unix)]
#[test]
fn install_skill_links_claude_skills_to_canonical_copy() {
    let fx = Fixture::new("install-skill-claude-link");
    let j = json_out(&fx.run(&["--json", "install-skill"]));
    assert_eq!(j["claude_link"]["action"], "created");
    assert_claude_link(&fx.root);

    // Idempotent.
    let again = json_out(&fx.run(&["--json", "install-skill"]));
    assert_eq!(again["claude_link"]["action"], "already_linked");
    assert_claude_link(&fx.root);

    // Human output mentions the link.
    let text = fx.run(&["install-skill"]);
    assert!(stdout(&text).contains("Claude Code link already in place"));

    // --dir installs never touch .claude.
    let custom = fx.root.join("custom-dir");
    let cj = json_out(&fx.run(&["--json", "install-skill", "--dir", custom.to_str().unwrap()]));
    assert!(cj.get("claude_link").is_none());
}

#[cfg(unix)]
#[test]
fn install_skill_no_claude_link_flag() {
    let fx = Fixture::new("install-skill-no-claude");
    let j = json_out(&fx.run(&["--json", "install-skill", "--no-claude-link"]));
    assert!(j.get("claude_link").is_none());
    assert!(fx.root.join(".agents/skills/doctrack/SKILL.md").is_file());
    assert!(fs::symlink_metadata(fx.root.join(".claude/skills/doctrack")).is_err());
}

#[cfg(unix)]
#[test]
fn install_skill_keeps_legacy_copy_unless_forced() {
    let fx = Fixture::new("install-skill-legacy-copy");
    let legacy = fx.write(".claude/skills/doctrack/SKILL.md", "v3 copy");

    let j = json_out(&fx.run(&["--json", "install-skill"]));
    assert_eq!(j["claude_link"]["action"], "skipped");
    assert!(
        j["claude_link"]["note"]
            .as_str()
            .unwrap()
            .contains("--force")
    );
    assert_eq!(fs::read_to_string(&legacy).unwrap(), "v3 copy");

    let forced = json_out(&fx.run(&["--json", "install-skill", "--force"]));
    assert_eq!(forced["claude_link"]["action"], "replaced");
    assert_claude_link(&fx.root);

    // A link pointing somewhere else is also left alone without --force.
    let fx2 = Fixture::new("install-skill-foreign-link");
    fs::create_dir_all(fx2.root.join("elsewhere")).unwrap();
    fs::write(fx2.root.join("elsewhere/SKILL.md"), "other").unwrap();
    fs::create_dir_all(fx2.root.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink("../../elsewhere", fx2.root.join(".claude/skills/doctrack"))
        .unwrap();
    let j2 = json_out(&fx2.run(&["--json", "install-skill"]));
    assert_eq!(j2["claude_link"]["action"], "skipped");
    assert_eq!(
        fs::read_link(fx2.root.join(".claude/skills/doctrack")).unwrap(),
        PathBuf::from("../../elsewhere")
    );
    assert_eq!(
        fs::read_to_string(fx2.root.join("elsewhere/SKILL.md")).unwrap(),
        "other"
    );
}

#[cfg(unix)]
#[test]
fn install_skill_never_deletes_canonical_through_linked_claude_skills_dir() {
    // Some repos link the whole `.claude/skills` directory to `.agents/skills`.
    let fx = Fixture::new("install-skill-linked-dir");
    fs::create_dir_all(fx.root.join(".agents/skills")).unwrap();
    fs::create_dir_all(fx.root.join(".claude")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", fx.root.join(".claude/skills")).unwrap();

    let j = json_out(&fx.run(&["--json", "install-skill", "--force"]));
    assert_eq!(j["claude_link"]["action"], "already_linked");
    assert!(fx.root.join(".agents/skills/doctrack/SKILL.md").is_file());
    assert!(
        fs::symlink_metadata(fx.root.join(".claude/skills"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[cfg(unix)]
#[test]
fn install_skill_links_when_canonical_is_a_managed_symlink() {
    // e.g. the doctrack repo itself links `.agents/skills/doctrack` to `skills/doctrack`.
    let fx = Fixture::new("install-skill-managed-symlink");
    fx.write("skills/doctrack/SKILL.md", "source skill");
    fs::create_dir_all(fx.root.join(".agents/skills")).unwrap();
    std::os::unix::fs::symlink(
        "../../skills/doctrack",
        fx.root.join(".agents/skills/doctrack"),
    )
    .unwrap();

    let j = json_out(&fx.run(&["--json", "install-skill"]));
    assert_eq!(j["skipped_symlink"], true);
    assert_eq!(j["claude_link"]["action"], "created");
    assert_eq!(
        fs::read_to_string(fx.root.join(".claude/skills/doctrack/SKILL.md")).unwrap(),
        "source skill"
    );
}

#[cfg(unix)]
#[test]
fn install_skill_global_links_home_claude_skills() {
    let fx = Fixture::new("install-skill-global-link");
    let home = fx.root.join("home");
    fs::create_dir_all(&home).unwrap();
    let out = fx.run_with_env(
        &["--json", "install-skill", "--global"],
        &[
            ("DOCTRACK_NO_UPDATE_CHECK", Some("1")),
            ("HOME", Some(home.to_str().unwrap())),
        ],
    );
    let j = json_out(&out);
    assert_eq!(j["scope"], "global");
    assert_eq!(j["claude_link"]["action"], "created");
    assert_claude_link(&home);
    assert!(fs::symlink_metadata(fx.root.join(".claude/skills/doctrack")).is_err());
}

#[cfg(unix)]
#[test]
fn setup_hooks_claude_links_installed_skill() {
    // Without a canonical skill there is nothing to link: a note, no link.
    let bare = Fixture::new("hooks-claude-no-skill");
    let j = json_out(&bare.run(&["--json", "setup-hooks", "claude"]));
    assert!(j["notes"].to_string().contains("install-skill"));
    assert!(fs::symlink_metadata(bare.root.join(".claude/skills/doctrack")).is_err());

    let fx = Fixture::new("hooks-claude-skill-link");
    assert!(
        fx.run(&["install-skill", "--no-claude-link"])
            .status
            .success()
    );
    let j = json_out(&fx.run(&["--json", "setup-hooks", "claude"]));
    let installed = j["installed"].as_array().unwrap();
    assert!(
        installed
            .iter()
            .any(|h| h["target"] == "claude-skill-link" && h["action"] == "created"),
        "{j}"
    );
    assert_claude_link(&fx.root);

    // Git-only setup leaves `.claude` alone.
    let git = Fixture::new("hooks-git-no-link");
    assert!(
        git.run(&["install-skill", "--no-claude-link"])
            .status
            .success()
    );
    fs::create_dir_all(git.root.join(".git/hooks")).unwrap();
    assert!(git.run(&["setup-hooks", "git"]).status.success());
    assert!(fs::symlink_metadata(git.root.join(".claude/skills/doctrack")).is_err());
}

#[cfg(unix)]
#[test]
fn migrate_keeps_claude_skill_link_and_flags_gaps() {
    let hints = |fx: &Fixture| -> String {
        let j = json_out(&fx.run(&["--json", "migrate", "--dry-run"]));
        j["cleanup_hints"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .filter(|s| !s.contains("doctrack-mcp"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    // Linked: no hint suggests removing it, and nothing is deleted.
    let linked = Fixture::new("mig-claude-linked");
    assert!(linked.run(&["install-skill"]).status.success());
    assert!(!hints(&linked).contains(".claude/skills/doctrack"));
    assert!(linked.run(&["migrate"]).status.success());
    assert_claude_link(&linked.root);

    // Canonical present, Claude Code in use, no link: suggest linking.
    let unlinked = Fixture::new("mig-claude-unlinked");
    assert!(
        unlinked
            .run(&["install-skill", "--no-claude-link"])
            .status
            .success()
    );
    fs::create_dir_all(unlinked.root.join(".claude")).unwrap();
    let h = hints(&unlinked);
    assert!(h.contains("doctrack install-skill"), "{h}");
    assert!(!h.contains("remove"), "{h}");

    // Separate copy shadowing the canonical one: suggest --force.
    let copy = Fixture::new("mig-claude-copy");
    assert!(
        copy.run(&["install-skill", "--no-claude-link"])
            .status
            .success()
    );
    copy.write(".claude/skills/doctrack/SKILL.md", "v3 copy");
    assert!(hints(&copy).contains("install-skill --force"));

    // Only a v3 copy: move it to `.agents/skills`.
    let v3 = Fixture::new("mig-claude-v3-only");
    v3.write(".claude/skills/doctrack/SKILL.md", "v3 copy");
    let h = hints(&v3);
    assert!(h.contains("install-skill --force"), "{h}");
    assert!(!h.contains("optionally remove"), "{h}");
}

#[test]
fn migrate_suggests_style_pass_without_rewriting_prose() {
    let fx = Fixture::new("mig-style-pass");
    let old = "---\ntitle: Old\ntype: component\nlast_updated: \"2026-11-01\"\n---\n\n# Old\n\nIt is important to note that this serves as a pivotal layer.\n";
    let new = "---\ntitle: New\ntype: component\nlast_updated: \"2026-12-20\"\n---\n\n# New\n\nParses the config.\n";
    let old_path = fx.write(".doctrack/components/old.md", old);
    fx.write(".doctrack/components/new.md", new);

    let j = json_out(&fx.run(&["--json", "migrate", "--dry-run"]));
    let hints = j["cleanup_hints"].to_string();
    assert!(hints.contains("1 note(s) predate"), "{hints}");
    assert!(hints.contains("Rewrite notes for style"), "{hints}");

    assert!(fx.run(&["migrate"]).status.success());
    let after = fs::read_to_string(&old_path).unwrap();
    assert!(
        after.contains("It is important to note that this serves as a pivotal layer."),
        "migrate must not rewrite prose: {after}"
    );

    // No older notes: no suggestion.
    let fresh = Fixture::new("mig-style-none");
    fresh.write(".doctrack/components/new.md", new);
    let j = json_out(&fresh.run(&["--json", "migrate", "--dry-run"]));
    assert!(!j["cleanup_hints"].to_string().contains("predate"));
}

#[test]
fn coverage_counts_only_files_a_note_names_and_shows_gaps_in_its_first_line() {
    let fx = Fixture::new("coverage-gaps");
    let tags = "tags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\n";
    fx.write("src/named.rs", "pub fn named_fn() {}\n");
    fx.write("src/mentioned.rs", "pub struct OnlyMentioned;\n");
    fx.write("src/registry_only.rs", "pub fn registry_only_fn() {}\n");
    fx.write("src/nothing.rs", "pub fn nothing_fn() {}\n");
    fx.note(
        "components/core/named.md",
        &format!(
            "---\ntype: component\nfiles:\n  - src/named.rs\n{tags}---\n# Named\n\nThe `OnlyMentioned` type lives elsewhere.\n"
        ),
    );
    fx.note(
        "features/core.md",
        "---\ntype: feature\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Core\n",
    );
    fx.note(
        "_project.md",
        "---\ntype: index\ntags:\n  - doctrack/type/index\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# P\n\n## File Registry\n\n| Source File | Feature | Component |\n|---|---|---|\n| src/named.rs | core | named |\n| src/registry_only.rs | core | never-written |\n",
    );

    let cov = fx.run(&["--json", "coverage"]);
    assert!(cov.status.success(), "{}", stderr(&cov));
    let j: serde_json::Value = serde_json::from_str(&stdout(&cov)).unwrap();
    let list = |k: &str| -> Vec<String> {
        j[k].as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        list("undocumented_files"),
        vec!["src/nothing.rs".to_string()]
    );
    // A registry row alone still points at a file, so its symbols link; it
    // does not count as a note naming the file.
    assert_eq!(
        list("symbol_only_files"),
        vec![
            "src/mentioned.rs".to_string(),
            "src/registry_only.rs".to_string()
        ]
    );
    assert_eq!(j["registry_rows_without_note"], 1);

    let text = stdout(&fx.run(&["coverage"]));
    let first = text.lines().next().unwrap();
    assert!(
        first.contains("(1 undocumented, 2 named only by a symbol)"),
        "{first}"
    );
    assert!(
        first.contains("1 registry row(s) name a missing note"),
        "{first}"
    );
}

const MARKED_NOTE: &str = "---\ntype: feature\n<<<<<<< ours\nsummary: Ours.\n=======\nsummary: Theirs.\n>>>>>>> theirs\ntags:\n  - doctrack/type/feature\n---\n# Marked\n";
const FENCED_EXAMPLE_NOTE: &str = "---\ntype: concept\nsummary: How a git conflict looks.\ntags:\n  - doctrack/type/concept\n---\n# Conflicts\n\nTitle\n=======\n\n```text\n<<<<<<< HEAD\nmine\n=======\nyours\n>>>>>>> branch\n```\n";

#[test]
fn validate_rejects_conflict_markers_but_not_fenced_examples() {
    let fx = Fixture::new("validate-markers");
    fx.note("features/marked.md", MARKED_NOTE);
    fx.note(
        "features/body.md",
        "---\ntype: feature\ntags:\n  - doctrack/type/feature\n---\n# Body\n\n<<<<<<< HEAD\nOne.\n=======\nTwo.\n>>>>>>> other\n",
    );
    fx.note("concepts/example.md", FENCED_EXAMPLE_NOTE);

    for note in ["features/marked.md", "features/body.md"] {
        let out = fx.run(&["validate", note, "--json"]);
        assert_eq!(out.status.code(), Some(1), "{note}: {}", stdout(&out));
        let j: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
        let issues = j["results"][0]["issues"].as_array().unwrap();
        let marker = issues
            .iter()
            .find(|i| i["kind"] == "conflict_marker")
            .unwrap_or_else(|| panic!("{note}: no conflict_marker issue in {j}"));
        assert_eq!(marker["severity"], "error");
    }

    let ok = fx.run(&["validate", "concepts/example.md", "--json"]);
    let j: serde_json::Value = serde_json::from_str(&stdout(&ok)).unwrap();
    assert!(
        !j.to_string().contains("conflict_marker"),
        "fenced example flagged: {j}"
    );
}

#[cfg(unix)]
#[test]
fn pre_commit_rejects_conflict_markers_with_and_without_doctrack() {
    let fx = Fixture::new("hook-markers");
    let bin_dir = PathBuf::from(env!("CARGO_BIN_EXE_doctrack"))
        .parent()
        .unwrap()
        .to_path_buf();
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    // PATH without the doctrack binary: only the shell-and-awk check runs.
    let bare_path = std::env::join_paths(
        std::env::split_paths(&old_path).filter(|p| !p.join("doctrack").exists()),
    )
    .unwrap();
    let with_doctrack = {
        let mut paths = vec![bin_dir];
        paths.extend(std::env::split_paths(&bare_path));
        std::env::join_paths(paths).unwrap()
    };
    let git = |path: &std::ffi::OsStr, args: &[&str]| -> Output {
        Command::new("git")
            .args(args)
            .current_dir(&fx.root)
            .env("PATH", path)
            .env("DOCTRACK_ROOT", &fx.root)
            .env("DOCTRACK_NO_UPDATE_CHECK", "1")
            .output()
            .unwrap()
    };
    let bare = bare_path.as_os_str();
    assert!(git(bare, &["init", "-q"]).status.success());
    git(bare, &["config", "user.name", "Doctrack Test"]);
    git(bare, &["config", "user.email", "test@doctrack.local"]);
    assert!(fx.run(&["setup-hooks", "git"]).status.success());

    // A fenced example and a heading underline commit fine.
    fx.note("concepts/example.md", FENCED_EXAMPLE_NOTE);
    git(bare, &["add", "-A"]);
    let ok = git(bare, &["commit", "-q", "-m", "example"]);
    assert!(ok.status.success(), "{}", stderr(&ok));

    // A note with markers is refused, with and without doctrack on PATH.
    fx.note("features/marked.md", MARKED_NOTE);
    git(bare, &["add", "-A"]);
    for path in [bare, with_doctrack.as_os_str()] {
        let refused = git(path, &["commit", "-q", "-m", "marked"]);
        assert!(
            !refused.status.success(),
            "commit with markers went through"
        );
        let err = stderr(&refused);
        assert!(err.contains("conflict markers"), "{err}");
        assert!(err.contains(".doctrack/features/marked.md"), "{err}");
    }

    // The check reads the staged blob: fixing only the working tree is not enough.
    fx.note(
        "features/marked.md",
        "---\ntype: feature\nsummary: Ours.\ntags:\n  - doctrack/type/feature\n---\n# Marked\n",
    );
    assert!(
        !git(bare, &["commit", "-q", "-m", "marked"])
            .status
            .success()
    );
    git(bare, &["add", "-A"]);
    let fixed = git(bare, &["commit", "-q", "-m", "marked"]);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
}
