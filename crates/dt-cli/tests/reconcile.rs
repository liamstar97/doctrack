//! `doctrack reconcile plan | apply --mechanical | signal` against seeded
//! vaults in real git repos. The signal tests sit just below and just above
//! each threshold, so a change to a threshold or to how it is counted fails
//! here first.

mod common;

use std::collections::BTreeMap;
use std::process::Output;

use common::*;
use dt_cli::mode::file_hashes;
use dt_cli::reconcile::{CONFIG_FILE, PLAN_FILE, rules_version};
use serde_json::Value;

fn json(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "doctrack failed:\n{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("bad json ({e}): {}", text(&out.stdout)))
}

fn commit(repo: &Repo, msg: &str) {
    repo.ok(&["add", "-A"]);
    repo.ok(&["commit", "-q", "--no-verify", "-m", msg]);
}

/// A note that passes every shape check, covering `src/<file>.rs`.
fn clean_note(name: &str, feature: &str, file: &str) -> String {
    format!(
        "---\ntype: component\ndoctrack_version: \"4.1.0\"\nsummary: Handles {name}.\naliases:\n  - {name}\nfeature: \"[[features/{feature}]]\"\nfiles:\n  - src/{file}.rs\ntags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# {name}\n\n> [!abstract] At a glance\n> Handles {name}.\n\n## Overview\n\nHandles {name} in `src/{file}.rs`.\n"
    )
}

fn feature_note(feature: &str) -> String {
    format!(
        "---\ntype: feature\ndoctrack_version: \"4.1.0\"\nsummary: The {feature} feature.\naliases:\n  - {feature} feature\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# {feature} feature\n\n> [!abstract] At a glance\n> The {feature} feature.\n\n## Overview\n\nThe {feature} feature.\n"
    )
}

const TEN_LINES: &str = "fn l1() {}\nfn l2() {}\nfn l3() {}\nfn l4() {}\nfn l5() {}\nfn l6() {}\nfn l7() {}\nfn l8() {}\nfn l9() {}\nfn l10() {}\n";

/// A vault of `features/auth` plus `n` clean component notes, each over its
/// own ten-line file, with doctrack.toml at the current rules. Notes listed in
/// `failing` lose their At a glance box.
fn seed(name: &str, n: usize, failing: &[usize]) -> Repo {
    let repo = Repo::new(name);
    std::fs::remove_file(repo.root.join(".doctrack/features/auth.md")).unwrap();
    for f in ["src/a.rs", "src/b.rs", "src/c.rs", "src/x.rs"] {
        std::fs::remove_file(repo.root.join(f)).unwrap();
    }
    repo.write(".doctrack/features/auth.md", &feature_note("auth"));
    for i in 0..n {
        let mut note = clean_note(&format!("Part {i}"), "auth", &format!("n{i}"));
        if failing.contains(&i) {
            note = note.replace("> [!abstract] At a glance\n", "");
        }
        repo.write(&format!(".doctrack/components/auth/part-{i}.md"), &note);
        repo.write(&format!("src/n{i}.rs"), TEN_LINES);
    }
    repo.write(
        &format!(".doctrack/{CONFIG_FILE}"),
        &format!("[reconcile]\nrules_version = \"{}\"\n", rules_version()),
    );
    commit(&repo, "seed vault");
    repo
}

fn signal(repo: &Repo) -> Value {
    json(&repo.doctrack(&["--json", "reconcile", "signal"]))
}

#[test]
fn failing_share_recommends_a_pass_only_over_twenty_percent() {
    // 11 notes: the feature plus 10 components. 2 failing is 18%, 3 is 27%.
    let below = seed("rc-fail-below", 10, &[0, 1]);
    let s = signal(&below);
    assert_eq!(s["failing"], 2);
    assert_eq!(s["recommended"], false, "{s}");

    let above = seed("rc-fail-above", 10, &[0, 1, 2]);
    let s = signal(&above);
    assert_eq!(s["failing"], 3);
    assert_eq!(s["failing_pct"], 27);
    assert_eq!(s["recommended"], true, "{s}");
    let line = text(&above.doctrack(&["refresh"]).stdout);
    assert!(
        line.contains("A reconcile pass is recommended: 27% of notes fail current checks."),
        "{line}"
    );
}

#[test]
fn new_shape_rules_come_from_doctrack_toml_then_the_oldest_note() {
    let repo = seed("rc-rules", 4, &[]);
    let s = signal(&repo);
    assert_eq!(s["rules_source"], CONFIG_FILE);
    assert_eq!(s["new_rules"], serde_json::json!([]));
    assert_eq!(s["recommended"], false, "{s}");
    assert!(
        !text(&repo.doctrack(&["refresh"]).stdout).contains("reconcile"),
        "refresh stays quiet when no pass is recommended"
    );

    repo.write(
        &format!(".doctrack/{CONFIG_FILE}"),
        "[reconcile]\nrules_version = \"4.1.2\"\n",
    );
    let s = signal(&repo);
    let rules: Vec<&str> = s["new_rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(rules.contains(&"at-a-glance") && rules.contains(&"bullet-length"));
    assert!(!rules.contains(&"summary-length"), "added in 4.1.2 itself");
    assert!(
        !rules.contains(&"broken-link-one-target"),
        "mechanical rules that don't change note shape aren't counted"
    );
    assert_eq!(s["recommended"], true);

    std::fs::remove_file(repo.root.join(".doctrack").join(CONFIG_FILE)).unwrap();
    let s = signal(&repo);
    assert_eq!(s["rules_source"], "oldest doctrack_version");
    assert_eq!(s["rules_since"], "4.1.0");
    assert!(
        s["new_rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "summary-length")
    );
}

#[test]
fn code_moved_counts_notes_over_thirty_percent_and_recommends_over_fifteen() {
    let repo = seed("rc-moved", 10, &[]);
    // Changing one line of ten is 2 changed lines (one out, one in): 20%,
    // under the 30% a note needs. Two lines is 40%.
    for i in 0..4 {
        repo.edit(&format!("src/n{i}.rs"), "fn l1() {}", "fn one() {}");
    }
    commit(&repo, "small edits");
    let s = signal(&repo);
    assert_eq!(s["moved"], 0, "{s}");

    // One note's code moved: 1 of 11 notes is 9%, under 15%.
    repo.edit("src/n0.rs", "fn l2() {}", "fn two() {}");
    commit(&repo, "one moved");
    let s = signal(&repo);
    assert_eq!(s["moved"], 1);
    assert_eq!(s["recommended"], false, "{s}");

    // Two notes: 18%, over 15%.
    repo.edit("src/n1.rs", "fn l2() {}", "fn two() {}");
    commit(&repo, "two moved");
    let s = signal(&repo);
    assert_eq!(s["moved"], 2);
    assert_eq!(s["moved_pct"], 18);
    assert_eq!(s["recommended"], true, "{s}");

    // Editing a note resets its clock.
    repo.edit(
        ".doctrack/components/auth/part-0.md",
        "## Overview",
        "## Overview\n\nUpdated.",
    );
    commit(&repo, "note updated");
    assert_eq!(signal(&repo)["moved"], 1);
}

#[test]
fn last_pass_is_shown_but_never_recommends_alone() {
    let repo = seed("rc-last", 10, &[]);
    let head = text(&repo.ok(&["rev-parse", "HEAD"]).stdout)
        .trim()
        .to_string();
    repo.write(
        &format!(".doctrack/{CONFIG_FILE}"),
        &format!(
            "[reconcile]\nrules_version = \"{}\"\nlast_pass_date = \"2026-01-01\"\nlast_pass_commit = \"{head}\"\n",
            rules_version()
        ),
    );
    commit(&repo, "record pass");
    repo.write("src/n0.rs", "fn only() {}\n");
    commit(&repo, "later");
    let s = json(&repo.doctrack_at("2026-12-14T09:00:00Z", &["--json", "reconcile", "signal"]));
    assert_eq!(s["last_pass"]["commits_since"], 2);
    assert_eq!(s["last_pass"]["days_since"], 347);
    assert_eq!(s["recommended"], false);
}

fn batches(plan: &Value) -> Vec<(String, String, Vec<String>)> {
    plan["batches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["id"].as_str().unwrap().to_string(),
                b["work"].as_str().unwrap().to_string(),
                b["notes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .chain(b["files"].as_array().unwrap())
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn plan_is_stable_splits_features_and_puts_new_files_last() {
    let failing: Vec<usize> = (0..13).collect();
    let repo = seed("rc-plan", 14, &failing);
    // A second feature with one failing note and a long summary.
    repo.write(".doctrack/features/billing.md", &feature_note("billing"));
    let long = format!("summary: {}\n", "word ".repeat(45).trim());
    repo.write(
        ".doctrack/components/billing/invoice.md",
        &clean_note("Invoice", "billing", "inv").replace("summary: Handles Invoice.\n", &long),
    );
    repo.write("src/inv.rs", TEN_LINES);
    repo.write("src/undocumented.rs", "pub fn nobody() {}\n");
    commit(&repo, "more");

    let p1 = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    let p2 = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    assert_eq!(
        batches(&p1),
        batches(&p2),
        "the same vault gives the same plan"
    );

    let b = batches(&p1);
    // 13 failing auth notes: one batch of 10 and one of 3, worst first.
    assert_eq!(b[0].2.len(), 10);
    assert_eq!(b[1].2.len(), 3);
    assert!(b[0].2.iter().all(|n| n.starts_with("components/auth/")));
    assert_eq!(b[2].2, vec!["components/billing/invoice.md".to_string()]);
    assert_eq!(b[2].1, "shape");
    // New notes come last.
    let last = b.last().unwrap();
    assert_eq!(last.1, "new");
    assert!(last.2.contains(&"src/undocumented.rs".to_string()));
    assert!(b[..b.len() - 1].iter().all(|x| x.1 != "new"));
    assert_eq!(p1["estimate"]["batches"], b.len());
    assert!(p1["estimate"]["tokens"].as_u64().unwrap() > 0);

    // Clean notes never reach the plan.
    let notes: Vec<&str> = p1["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["path"].as_str().unwrap())
        .collect();
    assert!(!notes.contains(&"components/auth/part-13.md"));

    // --paths narrows the plan to one folder.
    let scoped = json(&repo.doctrack(&[
        "--json",
        "reconcile",
        "plan",
        "--full",
        "--paths",
        "components/billing",
    ]));
    assert_eq!(batches(&scoped).len(), 1);
}

fn set_status(repo: &Repo, statuses: &[&str]) {
    let path = repo.root.join(".doctrack").join(PLAN_FILE);
    let mut plan: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    for (i, st) in statuses.iter().enumerate() {
        plan["batches"][i]["status"] = Value::from(*st);
    }
    std::fs::write(&path, plan.to_string()).unwrap();
}

#[test]
fn plan_keeps_started_batches_so_a_pass_can_resume() {
    let failing: Vec<usize> = (0..13).collect();
    let repo = seed("rc-resume", 13, &failing);
    let first = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    assert_eq!(batches(&first).len(), 2);
    set_status(&repo, &["done"]);

    let again = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    assert_eq!(again["batches"][0]["status"], "done");
    assert_eq!(batches(&again)[0], batches(&first)[0]);
    let path = repo.root.join(".doctrack").join(PLAN_FILE);
    assert!(
        !path.with_extension("json.tmp").exists(),
        "the plan is written through a temp file and renamed"
    );

    // A new failing note joins a new batch; the finished one keeps its notes and id.
    repo.write(
        ".doctrack/components/auth/part-13.md",
        &clean_note("Part 13", "auth", "n0").replace("> [!abstract] At a glance\n", ""),
    );
    let grown = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    let b = batches(&grown);
    assert_eq!(b[0], batches(&first)[0]);
    assert!(
        b[1..]
            .iter()
            .any(|x| x.2.contains(&"components/auth/part-13.md".to_string()))
    );
    assert!(b[1..].iter().all(|x| x.0 != "b01"));

    // --restart drops the progress.
    let fresh = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full", "--restart"]));
    assert!(
        fresh["batches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["status"] == "pending")
    );

    // Once every batch is done, the next plan starts from scratch.
    let n = fresh["batches"].as_array().unwrap().len();
    set_status(&repo, &vec!["done"; n]);
    let after = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    assert!(
        after["batches"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["status"] == "pending")
    );
}

#[test]
fn plan_checks_only_rules_since_the_last_pass_unless_full() {
    let repo = seed("rc-scope", 2, &[0]);
    let plan = json(&repo.doctrack(&["--json", "reconcile", "plan"]));
    assert_eq!(plan["rules"], serde_json::json!([]));
    assert_eq!(plan["batches"].as_array().unwrap().len(), 0);
    let full = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    assert!(full["rules_since"].is_null());
    assert_eq!(full["batches"][0]["notes"][0], "components/auth/part-0.md");
}

#[test]
fn mechanical_apply_fixes_links_and_tables_once_and_loses_nothing() {
    let repo = seed("rc-apply", 2, &[]);
    repo.write(
        ".doctrack/components/auth/part-0.md",
        &clean_note("Part 0", "auth", "n0").replace(
            "## Overview\n",
            "## Overview\n\nSee [[old/part-1|Part one]] and [[part-1#Overview]].\n\n| Note | Why |\n|---|---|\n| [[components/auth/part-1|Part one]] | sibling |\n\n```\n[[old/part-1]]\n```\n",
        ),
    );
    commit(&repo, "drift");
    let before = file_hashes(&repo.root.join(".doctrack")).unwrap().len();

    let plan = json(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]));
    let rules: Vec<String> = plan["notes"][0]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["rule"].as_str().unwrap().to_string())
        .collect();
    assert!(
        rules.contains(&"broken-link-one-target".to_string()),
        "{rules:?}"
    );
    assert!(rules.contains(&"table-link-pipe".to_string()), "{rules:?}");
    assert_eq!(plan["mechanical_notes"], 1);

    let dry = json(&repo.doctrack(&["--json", "reconcile", "apply", "--mechanical", "--dry-run"]));
    assert_eq!(dry["links_repointed"], 1);
    assert!(
        repo.read(".doctrack/components/auth/part-0.md")
            .contains("[[old/part-1|")
    );

    let first = json(&repo.doctrack(&["--json", "reconcile", "apply", "--mechanical"]));
    assert_eq!(first["links_repointed"], 1);
    assert_eq!(first["notes_removed"], serde_json::json!([]));
    let note = repo.read(".doctrack/components/auth/part-0.md");
    assert!(
        note.contains("[[components/auth/part-1|Part one]]"),
        "{note}"
    );
    assert!(
        note.contains("[[part-1#Overview]]"),
        "a link that resolves is left alone"
    );
    assert!(
        note.contains("[[components/auth/part-1\\|Part one]]"),
        "{note}"
    );
    assert!(
        note.contains("```\n[[old/part-1]]\n```"),
        "fenced code is left alone"
    );

    let hashes = file_hashes(&repo.root.join(".doctrack")).unwrap();
    let second = json(&repo.doctrack(&["--json", "reconcile", "apply", "--mechanical"]));
    assert_eq!(second["links_repointed"], 0);
    assert_eq!(second["migrate_actions"], serde_json::json!([]));
    let again = file_hashes(&repo.root.join(".doctrack")).unwrap();
    let diff: BTreeMap<_, _> = again
        .iter()
        .filter(|(k, v)| hashes.get(*k) != Some(*v) && !k.starts_with(".cache"))
        .collect();
    assert!(diff.is_empty(), "a second apply changed {diff:?}");
    assert!(again.len() >= before, "no file was removed");

    let validate = json(&repo.doctrack(&["--json", "validate", "--all"]));
    assert_eq!(validate["error_count"], 0, "{validate}");
}

#[test]
fn apply_needs_mechanical_and_plan_needs_a_vault() {
    let repo = seed("rc-usage", 1, &[]);
    let out = repo.doctrack(&["reconcile", "apply"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("--mechanical"));
    std::fs::remove_dir_all(repo.root.join(".doctrack")).unwrap();
    let out = repo.doctrack(&["reconcile", "plan"]);
    assert!(!out.status.success());
}

#[test]
fn init_records_the_current_rules() {
    let repo = Repo::new("rc-init");
    std::fs::remove_dir_all(repo.root.join(".doctrack")).unwrap();
    let out = repo.doctrack(&["init", "--mode", "shared"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let toml = repo.read(&format!(".doctrack/{CONFIG_FILE}"));
    assert!(
        toml.contains(&format!("rules_version = \"{}\"", rules_version())),
        "{toml}"
    );
    assert!(!toml.contains("last_pass"), "no pass has run yet");
}
