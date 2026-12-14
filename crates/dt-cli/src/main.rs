use std::path::PathBuf;

use anyhow::Result;
use serde::Serialize;

use dt_cli::commands::{
    self, UpdateOptions, format_backlinks, format_cache_clear, format_cache_status,
    format_coverage, format_docs, format_impact, format_refresh, format_resolve, format_search,
    format_stale, format_validate,
};
use dt_cli::hooks::{self, HookTarget, SetupHooksOptions, format_setup_hooks};
use dt_cli::install_skill::{self, InstallSkillOptions, format_install_skill};
use dt_cli::merge_driver;
use dt_cli::migrate::{self, MigrateOptions, MigrateScope, format_migrate};
use dt_cli::mode::{self as vault_mode, format_init, format_mode, format_vault_path};
use dt_cli::mv::{self, format_move};
use dt_cli::nav::{self as navigation, format_nav};
use dt_cli::obsidian::{self, ObsidianOptions, format_obsidian};
use dt_cli::resolve::{self as conflicts, ApplyOptions, Choice};
use dt_cli::update_check;
use dt_index::vault_location::Mode;

fn main() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    let mut json = false;
    let mut root_override: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0usize;
    while i < raw_args.len() {
        let arg = &raw_args[i];
        match arg.as_str() {
            "--json" => {
                json = true;
                i += 1;
            }
            "--root" => {
                let Some(val) = raw_args.get(i + 1) else {
                    eprintln!("doctrack: `--root` requires a directory path\n");
                    print_help();
                    std::process::exit(2);
                };
                root_override = Some(PathBuf::from(val));
                i += 2;
            }
            "-V" | "--version" => {
                println!("{}", version_string());
                return Ok(());
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            _ => {
                positional.push(arg.clone());
                i += 1;
            }
        }
    }

    if positional.is_empty() {
        print_help();
        return Ok(());
    }

    let root = root_override.unwrap_or_else(default_project_root);
    let cmd = positional[0].as_str();
    let rest = &positional[1..];

    match cmd {
        "coverage" | "--coverage" => {
            reject_extra_args(cmd, rest)?;
            let report = commands::coverage(&root)?;
            emit(&report, json, format_coverage)?;
        }
        "validate" | "--validate-note" => {
            let mut strict = false;
            let mut note: Option<String> = None;
            let mut all = false;
            for arg in rest {
                match arg.as_str() {
                    "--strict" => strict = true,
                    "--all" => all = true,
                    other if other.starts_with('-') => {
                        fail_usage(&format!("unknown option `{other}` for `validate`"));
                    }
                    other => {
                        if note.is_some() {
                            fail_usage("`validate` accepts at most one note path");
                        }
                        note = Some(other.to_string());
                    }
                }
            }
            if cmd == "--validate-note" && note.is_none() && !all {
                fail_usage("`--validate-note` requires a note path");
            }
            let target_note = if all { None } else { note.as_deref() };
            let mut report = commands::validate(&root, target_note)?;
            if !strict {
                report.drop_hints();
            }
            let should_fail = report.should_fail(strict);
            emit(&report, json, format_validate)?;
            if should_fail {
                std::process::exit(1);
            }
        }
        "impact" | "--check-impact" => {
            let file = require_single_arg(cmd, rest)?;
            let report = commands::impact(&root, file)?;
            emit(&report, json, format_impact)?;
        }
        "nav" => {
            let path = match rest {
                [] => None,
                [p] if !p.starts_with('-') => Some(p.as_str()),
                _ => fail_usage("`nav` accepts at most one note or code file path"),
            };
            let report = navigation::nav(&root, path)?;
            emit(&report, json, format_nav)?;
        }
        "docs" => {
            let file = require_single_arg(cmd, rest)?;
            let report = commands::docs_for_file(&root, file)?;
            emit(&report, json, format_docs)?;
        }
        "resolve" if rest.first().is_some_and(|a| a.starts_with("--")) => {
            run_resolve_conflicts(&root, rest, json)?;
        }
        "resolve" => {
            let symbol = require_single_arg(cmd, rest)?;
            let report = commands::resolve_symbol(&root, symbol)?;
            emit(&report, json, format_resolve)?;
        }
        "stale" => {
            reject_extra_args(cmd, rest)?;
            let report = commands::stale(&root)?;
            emit(&report, json, format_stale)?;
        }
        "refresh" => {
            reject_extra_args(cmd, rest)?;
            let report = commands::refresh(&root)?;
            emit(&report, json, format_refresh)?;
        }
        "search" => {
            if rest.is_empty() || rest.iter().any(|a| a.starts_with('-')) {
                fail_usage("`search` requires a query string");
            }
            let query = rest.join(" ");
            let report = commands::search(&root, &query)?;
            emit(&report, json, format_search)?;
        }
        "mv" => {
            let mut dry_run = false;
            let mut paths = Vec::new();
            for arg in rest {
                match arg.as_str() {
                    "--dry-run" => dry_run = true,
                    other if other.starts_with('-') => {
                        fail_usage(&format!("unknown option `{other}` for `mv`"));
                    }
                    other => paths.push(other),
                }
            }
            if paths.len() != 2 {
                fail_usage("`mv` requires `<old-note>` and `<new-note>`");
            }
            let report = mv::move_note(&root, paths[0], paths[1], dry_run)?;
            emit(&report, json, format_move)?;
        }
        "obsidian" => {
            let mut opts = ObsidianOptions::default();
            for arg in rest {
                match arg.as_str() {
                    "--dry-run" => opts.dry_run = true,
                    "--check" => opts.check = true,
                    other => fail_usage(&format!("unknown option `{other}` for `obsidian`")),
                }
            }
            let report = obsidian::obsidian(&root, opts)?;
            let stale = report.stale;
            emit(&report, json, format_obsidian)?;
            if opts.check && stale {
                std::process::exit(1);
            }
        }
        "backlinks" => {
            let note = require_single_arg(cmd, rest)?;
            let report = commands::backlinks(&root, note)?;
            emit(&report, json, format_backlinks)?;
        }
        "setup-hooks" | "--setup-hooks" => {
            let mut opts = SetupHooksOptions::default();
            let mut target: Option<HookTarget> = None;
            for arg in rest {
                match arg.as_str() {
                    "--install-script" => opts.install_script = true,
                    other if other.starts_with('-') => {
                        fail_usage(&format!("unknown option `{other}` for `setup-hooks`"));
                    }
                    other if target.is_some() => {
                        fail_usage(&format!(
                            "`setup-hooks` accepts at most one target name (got extra `{other}`)"
                        ));
                    }
                    other => {
                        target = Some(HookTarget::parse(other).unwrap_or_else(|e| {
                            fail_usage(&e.to_string());
                        }));
                    }
                }
            }
            let target = target.unwrap_or(HookTarget::Auto);
            let report = hooks::setup_hooks(&root, target, opts)?;
            emit(&report, json, format_setup_hooks)?;
        }
        "migrate" => {
            let mut opts = MigrateOptions::default();
            let mut check_only = false;
            let mut harness_only = false;
            let mut vault_only = false;
            for arg in rest {
                match arg.as_str() {
                    "--dry-run" => opts.dry_run = true,
                    "--check" => {
                        check_only = true;
                        opts.dry_run = true;
                    }
                    "--no-claude-shim" => opts.no_claude_shim = true,
                    "--harness-only" => harness_only = true,
                    "--vault-only" => vault_only = true,
                    other => fail_usage(&format!("unknown option `{other}` for `migrate`")),
                }
            }
            if harness_only && vault_only {
                fail_usage("`--harness-only` and `--vault-only` cannot be combined");
            }
            opts.scope = if harness_only {
                MigrateScope::HarnessOnly
            } else if vault_only {
                MigrateScope::VaultOnly
            } else {
                MigrateScope::All
            };

            let report = migrate::migrate(&root, opts)?;
            let needs_migration = report.needs_migration;
            emit(&report, json, format_migrate)?;
            if check_only && needs_migration {
                std::process::exit(1);
            }
        }
        "merge-driver" => {
            if !(3..=4).contains(&rest.len()) || rest.iter().any(|a| a.starts_with('-')) {
                fail_usage("`merge-driver` requires `<base> <ours> <theirs> [path]`");
            }
            let base = PathBuf::from(&rest[0]);
            let ours = PathBuf::from(&rest[1]);
            let theirs = PathBuf::from(&rest[2]);
            let display = rest.get(3).map(String::as_str);
            // Conflicts are kept as blocks with both versions, so the merge
            // itself always succeeds.
            merge_driver::run_merge_driver(&base, &ours, &theirs, display)?;
        }
        "cache" => {
            let sub = match rest {
                [] => "status",
                [s] if !s.starts_with('-') => s.as_str(),
                _ => fail_usage("`cache` accepts `status` (default) or `clear`"),
            };
            match sub {
                "status" => {
                    let report = commands::cache_status(&root)?;
                    emit(&report, json, format_cache_status)?;
                }
                "clear" => {
                    let report = commands::cache_clear(&root)?;
                    emit(&report, json, format_cache_clear)?;
                }
                other => {
                    fail_usage(&format!(
                        "unknown `cache` subcommand `{other}` (expected: status, clear)"
                    ));
                }
            }
        }
        "init" => {
            let mut mode: Option<Mode> = None;
            let mut idx = 0usize;
            while idx < rest.len() {
                match rest[idx].as_str() {
                    "--mode" => {
                        let Some(m) = rest.get(idx + 1).and_then(|v| Mode::parse(v)) else {
                            fail_usage("`init --mode` takes `shared` or `personal`");
                        };
                        mode = Some(m);
                        idx += 2;
                    }
                    other => fail_usage(&format!("unknown option `{other}` for `init`")),
                }
            }
            let mode = mode.unwrap_or_else(ask_mode);
            let report = vault_mode::init(&root, mode)?;
            emit(&report, json, format_init)?;
        }
        "mode" => {
            let mut target: Option<Mode> = None;
            let mut keep_shared = false;
            for arg in rest {
                match arg.as_str() {
                    "--keep-shared" => keep_shared = true,
                    other if target.is_none() && Mode::parse(other).is_some() => {
                        target = Mode::parse(other);
                    }
                    other => fail_usage(&format!(
                        "unknown argument `{other}` for `mode` (use `shared` or `personal`)"
                    )),
                }
            }
            let report = match target {
                Some(to) => vault_mode::set_mode(&root, to, keep_shared)?,
                None => {
                    if keep_shared {
                        fail_usage("`--keep-shared` goes with `mode personal`");
                    }
                    vault_mode::current(&root)
                }
            };
            emit(&report, json, format_mode)?;
        }
        "reconcile" => run_reconcile(&root, rest, json)?,
        "vault" => {
            if rest.first().map(String::as_str) != Some("path") || rest.len() > 1 {
                fail_usage("usage: doctrack vault path");
            }
            let report = vault_mode::vault_path(&root);
            let missing = !report.exists;
            emit(&report, json, format_vault_path)?;
            if missing {
                std::process::exit(1);
            }
        }
        "install-skill" => {
            let mut opts = InstallSkillOptions::default();
            let mut idx = 0usize;
            while idx < rest.len() {
                match rest[idx].as_str() {
                    "-g" | "--global" => {
                        opts.global = true;
                        idx += 1;
                    }
                    "--force" => {
                        opts.force = true;
                        idx += 1;
                    }
                    "--no-claude-link" => {
                        opts.no_claude_link = true;
                        idx += 1;
                    }
                    "--dir" => {
                        let Some(dir) = rest.get(idx + 1) else {
                            fail_usage("`install-skill --dir` requires a directory path");
                        };
                        opts.dir_override = Some(PathBuf::from(dir));
                        idx += 2;
                    }
                    other => {
                        fail_usage(&format!("unknown option `{other}` for `install-skill`"));
                    }
                }
            }
            let report = install_skill::install_skill(&root, opts)?;
            emit(&report, json, format_install_skill)?;
        }
        "update" | "--update" => {
            let mut opts = UpdateOptions::default();
            let mut check_only = false;
            let mut idx = 0usize;
            while idx < rest.len() {
                match rest[idx].as_str() {
                    "--check" => {
                        check_only = true;
                        idx += 1;
                    }
                    "--no-lsp" => {
                        opts.no_lsp = true;
                        idx += 1;
                    }
                    "--from-source" => {
                        opts.from_source = true;
                        idx += 1;
                    }
                    "--version" => {
                        let Some(ver) = rest.get(idx + 1) else {
                            fail_usage("`update --version` requires a release tag");
                        };
                        opts.version = Some(ver.clone());
                        idx += 2;
                    }
                    "--bin-dir" => {
                        let Some(dir) = rest.get(idx + 1) else {
                            fail_usage("`update --bin-dir` requires a directory path");
                        };
                        opts.bin_dir = Some(PathBuf::from(dir));
                        idx += 2;
                    }
                    other => fail_usage(&format!("unknown option `{other}` for `update`")),
                }
            }
            if check_only {
                let report = update_check::check_for_update_now(&root);
                emit(&report, json, update_check::format_update_check)?;
                if report.error.is_some() {
                    std::process::exit(2);
                }
                if report.update_available {
                    std::process::exit(1);
                }
            } else {
                commands::run_update(&version_string(), opts)?;
            }
        }
        other => {
            fail_usage(&format!("unrecognised command `{other}`"));
        }
    }

    Ok(())
}

fn default_project_root() -> PathBuf {
    std::env::var("DOCTRACK_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default())
}

fn version_string() -> String {
    format!(
        "doctrack {} ({})",
        env!("CARGO_PKG_VERSION"),
        env!("GIT_HASH")
    )
}

fn emit<T: Serialize>(value: &T, json: bool, text_fmt: fn(&T) -> String) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        println!("{}", text_fmt(value));
    }
    Ok(())
}

fn require_single_arg<'a>(cmd: &str, rest: &'a [String]) -> Result<&'a str> {
    match rest {
        [v] if !v.starts_with('-') => Ok(v.as_str()),
        _ => fail_usage(&format!("`{cmd}` requires a single argument")),
    }
}

fn reject_extra_args(cmd: &str, rest: &[String]) -> Result<()> {
    if !rest.is_empty() {
        fail_usage(&format!("`{cmd}` does not accept extra arguments"));
    }
    Ok(())
}

fn fail_usage(msg: &str) -> ! {
    eprintln!("doctrack: {msg}\n");
    print_help();
    std::process::exit(2);
}

/// `reconcile next` before anything started: show the estimate and ask on a
/// terminal. Anywhere else the answer is no, and `--yes` is needed.
fn confirm_on_terminal(h: &dt_cli::reconcile_pass::Handout) -> bool {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return false;
    }
    print!(
        "This pass covers about {} note(s) and {} new file(s) in {} batch(es), roughly {} tokens of agent work.\nStart the first batch? [y/N]: ",
        h.estimate.notes, h.estimate.new_files, h.estimate.batches, h.estimate.tokens
    );
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    matches!(line.trim(), "y" | "Y" | "yes" | "Yes")
}

/// `init` without `--mode`: ask on a terminal, and use shared otherwise.
fn ask_mode() -> Mode {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return Mode::Shared;
    }
    print!(
        "Where should the vault live?\n  shared: .doctrack/ in the repo, committed for everyone (default)\n  personal: outside the repo, only for you\nMode [shared]: "
    );
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    match line.trim() {
        "" => Mode::Shared,
        other => {
            Mode::parse(other).unwrap_or_else(|| fail_usage("mode must be `shared` or `personal`"))
        }
    }
}

fn print_help() {
    println!(
        "{}

{}

USAGE:
    doctrack [--json] [--root <DIR>] <COMMAND> [ARGS]

COMMANDS:
    init [--mode shared|personal]  Create an empty vault: in the repo (shared, committed)
                                   or outside it (personal). Asks when no mode is given
    mode [shared|personal]         Show the vault's mode, or switch it. Copies and checks
            [--keep-shared]        every file, stages changes, never commits
    vault path                     Print where the vault is; exits 1 if it doesn't exist
    coverage                       Vault coverage summary and undocumented files
    validate [NOTE | --all]        Validate file refs, wikilinks, tags, and Mermaid
                                   Pass --strict to exit 1 on warnings too
    impact <FILE>                  Notes affected by changes to FILE
    docs <FILE>                    Notes documenting FILE
    nav [NOTE | FILE]              Where a note's code references point, or which notes
                                   point at a file's symbols. No path: vault counts.
                                   Rewrites .cache/nav-v1.json
    resolve <SYMBOL>               Where SYMBOL is defined and which notes document it
    resolve --list                 Open merge conflicts in the vault, with both versions
    resolve --apply <ID>           Settle one: --take ours|theirs or --text <FILE|->
            [--drop <FACT> --reason <WHY>]  Refused if it loses a fact from either side
    resolve --defer <ID> --note <WHY>       Keep it open with a note
    resolve --flag <ID> --reason <WHY>      Mark a judgment call; tags the note conflicted
    resolve --auto                 Settle conflicts the code now decides (refresh runs this)
    resolve --check <BASE> <OURS> <THEIRS> <RESULT> [--drop <FACT>]...
                                   Coverage check on four files; exits 1 if a fact is lost
    reconcile plan [--full]        Check notes against the note rules and the code; write
            [--paths <P>...]       batches to .cache/reconcile-plan.json with a cost estimate.
            [--restart]            Default: rules new since the last pass, failing notes only.
                                   Keeps an unfinished pass's progress unless --restart
    reconcile next [--yes]         Hand out the next batch: notes, rules, code or diffs.
                                   The first batch needs --yes (or a yes on a terminal)
    reconcile done <BATCH>         Check the batch: validate, no fact lost, no finding left.
            [--removed <FACT> <WHY>]...  [--allow-findings]
    reconcile score                The vault's quality score (rules, links, coverage)
    reconcile report               The PR description for the pass, from its change log
    reconcile facts --before <DIR> Facts a saved copy of the vault has that the vault lost
    reconcile apply --mechanical   Fix what needs no agent: properties, table links, tags,
            [--dry-run]            hashes, doctrack_version, broken links with one target
    reconcile signal               Whether a pass is worth it (refresh shows the same line)
    stale                          List stale file refs and broken/ambiguous wikilinks
    refresh                        Prioritized plan of stale docs and undocumented code;
                                   settles merge conflicts the code decides
    search <QUERY>                 Fuzzy search vault notes (incl. body) and symbols
    mv <OLD> <NEW> [--dry-run]     Move/rename a note and rewrite incoming wikilinks
    backlinks <NOTE>               List notes whose wikilinks resolve to NOTE
    obsidian [--check|--dry-run]   Write the Obsidian browsing layer: _map.canvas, a
                                   _overview.md per folder, bookmarks, folder and graph
                                   colors. --check exits 1 when a shared file is stale
    setup-hooks [TARGET]           Install hooks for auto|claude|gemini|cursor|codex|copilot|git
            [--install-script]     (hooks skip silently when doctrack is not on PATH)
                                   --install-script also writes .doctrack/hooks/session-start.sh,
                                   which installs doctrack in fresh sessions
    migrate [--check|--dry-run]    Upgrade v2/v3 repo (AGENTS.md, tags, hooks, .mcp.json)
            [--harness-only|--vault-only] [--no-claude-shim]
    merge-driver <BASE> <OURS> <THEIRS> [PATH]
                                   Git merge driver for .doctrack/*.md; writes conflict
                                   blocks instead of markers
    cache [status | clear]         Inspect or clear the .doctrack/.cache/ symbol cache
    install-skill [-g|--global]    Install the embedded doctrack Agent Skill into
            [--dir <DIR>] [--force]  .agents/skills/doctrack and link
            [--no-claude-link]     .claude/skills/doctrack to it for Claude Code
    update [--check] [--no-lsp]    Check for or install doctrack updates from GitHub Releases
            [--from-source] [--version <TAG>] [--bin-dir <DIR>]

OPTIONS:
    --json                         Emit machine-readable JSON output
    --root <DIR>                   Project root (overrides DOCTRACK_ROOT and CWD)
    -V, --version                  Print version and git hash
    -h, --help                     Print this help

LEGACY FLAG ALIASES:
    --coverage, --validate-note <NOTE>, --check-impact <FILE>, --setup-hooks, --update

ENVIRONMENT:
    DOCTRACK_ROOT                  Project root (defaults to current directory)
    DOCTRACK_VAULT                 Vault folder (overrides the mode's location)
    DOCTRACK_DATA_DIR              Where personal vaults and their config live
    DOCTRACK_MAX_INDEXED_FILES     Cap on parsed source files (default: 20000)
    DOCTRACK_NO_UPDATE_CHECK       Disable automatic update check notices when set (or CI=1)",
        version_string(),
        env!("CARGO_PKG_DESCRIPTION"),
    );
}

/// `doctrack reconcile plan | apply --mechanical | signal | next | done | score | report | facts`.
fn run_reconcile(root: &std::path::Path, rest: &[String], json: bool) -> Result<()> {
    use dt_cli::reconcile;
    let Some(sub) = rest.first().map(String::as_str) else {
        fail_usage(
            "usage: doctrack reconcile plan|apply --mechanical|signal|next|done|score|report|facts",
        );
    };
    let args = &rest[1..];
    match sub {
        "plan" => {
            let mut opts = reconcile::PlanOptions::default();
            let mut in_paths = false;
            for a in args {
                match a.as_str() {
                    "--full" => {
                        opts.full = true;
                        in_paths = false;
                    }
                    // Both are the defaults; they are accepted so a script can say so.
                    "--since-rules" | "--only-failing" => in_paths = false,
                    "--paths" => in_paths = true,
                    "--restart" => {
                        opts.restart = true;
                        in_paths = false;
                    }
                    other if in_paths && !other.starts_with("--") => {
                        opts.paths.push(other.to_string())
                    }
                    other => fail_usage(&format!("unknown option `{other}` for `reconcile plan`")),
                }
            }
            if in_paths && opts.paths.is_empty() {
                fail_usage("`--paths` needs at least one path");
            }
            let plan = reconcile::plan(root, &opts)?;
            emit(&plan, json, reconcile::format_plan)?;
        }
        "apply" => {
            let mut mechanical = false;
            let mut dry_run = false;
            for a in args {
                match a.as_str() {
                    "--mechanical" => mechanical = true,
                    "--dry-run" => dry_run = true,
                    other => fail_usage(&format!("unknown option `{other}` for `reconcile apply`")),
                }
            }
            if !mechanical {
                fail_usage(
                    "`reconcile apply` needs `--mechanical`; agent batches use `reconcile next`",
                );
            }
            let report = reconcile::apply_mechanical(root, dry_run)?;
            emit(&report, json, reconcile::format_apply)?;
        }
        "signal" => {
            if !args.is_empty() {
                fail_usage("`reconcile signal` takes no options");
            }
            let s = reconcile::signal(root)?;
            emit(&s, json, reconcile::format_signal)?;
        }
        "next" => {
            let mut opts = dt_cli::reconcile_pass::NextOptions::default();
            for a in args {
                match a.as_str() {
                    "--yes" | "-y" => opts.yes = true,
                    other => fail_usage(&format!("unknown option `{other}` for `reconcile next`")),
                }
            }
            let mut h = dt_cli::reconcile_pass::next(root, &opts)?;
            if h.status == "confirm" && !json && confirm_on_terminal(&h) {
                opts.yes = true;
                h = dt_cli::reconcile_pass::next(root, &opts)?;
            }
            emit(&h, json, dt_cli::reconcile_pass::format_handout)?;
            if h.status == "confirm" {
                std::process::exit(3);
            }
        }
        "done" => {
            let mut opts = dt_cli::reconcile_pass::DoneOptions::default();
            let mut i = 0;
            while i < args.len() {
                match args[i].as_str() {
                    "--allow-findings" => opts.allow_findings = true,
                    "--removed" => {
                        let (Some(fact), Some(reason)) = (args.get(i + 1), args.get(i + 2)) else {
                            fail_usage("`--removed` needs a fact and a reason");
                        };
                        if reason.trim().is_empty() {
                            fail_usage("`--removed` needs a reason");
                        }
                        opts.removed.push(dt_cli::reconcile_pass::Removed {
                            fact: fact.clone(),
                            reason: reason.clone(),
                        });
                        i += 2;
                    }
                    other if !other.starts_with('-') && opts.batch.is_empty() => {
                        opts.batch = other.to_string()
                    }
                    other => fail_usage(&format!("unknown option `{other}` for `reconcile done`")),
                }
                i += 1;
            }
            if opts.batch.is_empty() {
                fail_usage("`reconcile done` needs a batch id, such as b01");
            }
            let r = dt_cli::reconcile_pass::done(root, &opts)?;
            emit(&r, json, dt_cli::reconcile_pass::format_done)?;
            if !r.ok {
                std::process::exit(1);
            }
        }
        "score" => {
            if !args.is_empty() {
                fail_usage("`reconcile score` takes no options");
            }
            let q = dt_cli::reconcile_pass::quality(root)?;
            emit(&q, json, dt_cli::reconcile_pass::format_quality)?;
        }
        "report" => {
            if !args.is_empty() {
                fail_usage("`reconcile report` takes no options");
            }
            let md = dt_cli::reconcile_pass::report(root)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({ "markdown": md }))?
                );
            } else {
                print!("{md}");
            }
        }
        "facts" => {
            let dir = match args {
                [flag, dir] if flag == "--before" => dir,
                _ => fail_usage("usage: doctrack reconcile facts --before <DIR>"),
            };
            let lost = dt_cli::reconcile_pass::facts_against(root, std::path::Path::new(dir))?;
            emit(&lost, json, dt_cli::reconcile_pass::format_facts)?;
            if !lost.is_empty() {
                std::process::exit(1);
            }
        }
        other => fail_usage(&format!(
            "unknown `reconcile` subcommand `{other}` (expected: plan, apply, signal, next, done, score, report, facts)"
        )),
    }
    Ok(())
}

/// `doctrack resolve --list | --apply <id> | --defer <id> | --flag <id> | --auto`.
fn run_resolve_conflicts(root: &std::path::Path, rest: &[String], json: bool) -> Result<()> {
    let mode = rest[0].as_str();
    let mut id: Option<String> = None;
    let mut take: Option<String> = None;
    let mut text_file: Option<String> = None;
    let mut drops: Vec<String> = Vec::new();
    let mut reason: Option<String> = None;
    let mut note: Option<String> = None;
    let mut i = 1usize;
    let value = |i: usize, flag: &str| -> String {
        match rest.get(i + 1) {
            Some(v) => v.clone(),
            None => fail_usage(&format!("`{flag}` needs a value")),
        }
    };
    let mut files: Vec<String> = Vec::new();
    if mode == "--check" {
        while let Some(v) = rest.get(i).filter(|v| !v.starts_with("--")) {
            files.push(v.clone());
            i += 1;
        }
        if files.len() != 4 {
            fail_usage("`resolve --check` needs BASE OURS THEIRS RESULT (use `-` for no base)");
        }
    }
    if matches!(mode, "--apply" | "--defer" | "--flag") {
        match rest.get(1) {
            Some(v) if !v.starts_with("--") => id = Some(v.clone()),
            _ => fail_usage(&format!("`resolve {mode}` needs a conflict id")),
        }
        i = 2;
    }
    while i < rest.len() {
        let flag = rest[i].as_str();
        match flag {
            "--take" => take = Some(value(i, flag)),
            "--text" => text_file = Some(value(i, flag)),
            "--drop" => drops.push(value(i, flag)),
            "--reason" => reason = Some(value(i, flag)),
            "--note" => note = Some(value(i, flag)),
            other => fail_usage(&format!("unknown option `{other}` for `resolve {mode}`")),
        }
        i += 2;
    }
    match mode {
        "--list" => {
            if i > 1 {
                fail_usage("`resolve --list` takes no other options");
            }
            let report = conflicts::list(root)?;
            emit(&report, json, conflicts::format_queue)?;
        }
        "--auto" => {
            if i > 1 {
                fail_usage("`resolve --auto` takes no other options");
            }
            let report = conflicts::auto(root)?;
            emit(&report, json, conflicts::format_auto)?;
        }
        "--apply" => {
            let choice = match (take.as_deref(), text_file.as_deref()) {
                (Some("ours"), None) => Choice::Ours,
                (Some("theirs"), None) => Choice::Theirs,
                (None, Some("-")) => {
                    let mut buf = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf)?;
                    Choice::Text(buf)
                }
                (None, Some(path)) => Choice::Text(std::fs::read_to_string(path)?),
                (Some(other), None) => {
                    fail_usage(&format!("`--take` is `ours` or `theirs`, not `{other}`"))
                }
                _ => fail_usage(
                    "`resolve --apply` needs one of `--take ours|theirs` or `--text <file|->`",
                ),
            };
            let report = conflicts::apply(
                root,
                &ApplyOptions {
                    id: id.unwrap_or_default(),
                    choice,
                    drops,
                    reason,
                },
            )?;
            let refused = !report.applied;
            emit(&report, json, conflicts::format_apply)?;
            if refused {
                std::process::exit(1);
            }
        }
        "--check" => {
            if take.is_some() || text_file.is_some() || note.is_some() || reason.is_some() {
                fail_usage("`resolve --check` takes only files and `--drop`");
            }
            let base = match files[0].as_str() {
                "-" => None,
                path => Some(std::fs::read_to_string(path)?),
            };
            let ours = std::fs::read_to_string(&files[1])?;
            let theirs = std::fs::read_to_string(&files[2])?;
            let result = std::fs::read_to_string(&files[3])?;
            let report = conflicts::check_facts(base.as_deref(), &ours, &theirs, &result, &drops);
            let failed = !report.missing.is_empty();
            emit(&report, json, conflicts::format_check)?;
            if failed {
                std::process::exit(1);
            }
        }
        "--defer" => {
            let Some(note) = note else {
                fail_usage("`resolve --defer` needs `--note <text>`");
            };
            let report = conflicts::defer(root, &id.unwrap_or_default(), &note)?;
            emit(&report, json, conflicts::format_update)?;
        }
        "--flag" => {
            let Some(reason) = reason else {
                fail_usage("`resolve --flag` needs `--reason <text>`");
            };
            let report = conflicts::flag(root, &id.unwrap_or_default(), &reason)?;
            emit(&report, json, conflicts::format_update)?;
        }
        other => fail_usage(&format!(
            "unknown mode `{other}` for `resolve`: use `--list`, `--apply`, `--defer`, `--flag`, `--auto` or `--check`, or give a symbol name"
        )),
    }
    Ok(())
}
