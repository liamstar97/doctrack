//! `doctrack reconcile next | done | score | report | facts`: the agent side
//! of a pass, played by the test itself against seeded vaults in real git
//! repos.

mod common;

use std::process::Output;

use common::*;
use dt_cli::reconcile::{CONFIG_FILE, PLAN_FILE, rules_version};
use dt_cli::reconcile_pass::{LOG_FILE, PLACEHOLDER};
use serde_json::Value;

fn json_ok(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "doctrack failed:\n{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    parse(out)
}

fn parse(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("bad json ({e}): {}", text(&out.stdout)))
}

fn commit(repo: &Repo, msg: &str) {
    repo.ok(&["add", "-A"]);
    repo.ok(&["commit", "-q", "--no-verify", "-m", msg]);
}

fn note(name: &str, file: &str, glance: bool) -> String {
    let glance = if glance {
        format!("> [!abstract] At a glance\n> Handles {name}.\n\n")
    } else {
        String::new()
    };
    format!(
        "---\ntype: component\ndoctrack_version: \"4.1.0\"\nsummary: Handles {name}.\naliases:\n  - {name}\nfeature: \"[[features/auth]]\"\nfiles:\n  - src/{file}.rs\ntags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# {name}\n\n{glance}## Overview\n\nHandles {name} in `src/{file}.rs`.\n\n| Symbol | File |\n|---|---|\n| `{file}_main` | src/{file}.rs |\n"
    )
}

const FEATURE: &str = "---\ntype: feature\ndoctrack_version: \"4.1.0\"\nsummary: The auth feature.\naliases:\n  - auth feature\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# auth feature\n\n> [!abstract] At a glance\n> The auth feature.\n\n## Overview\n\nThe auth feature.\n";

const TEN_LINES: &str = "fn l1() {}\nfn l2() {}\nfn l3() {}\nfn l4() {}\nfn l5() {}\nfn l6() {}\nfn l7() {}\nfn l8() {}\nfn l9() {}\nfn l10() {}\n";

/// `features/auth` plus `n` component notes; those in `failing` have no At a
/// glance box. The vault is at the current rules, so plans need `--full`.
fn seed(name: &str, n: usize, failing: &[usize]) -> Repo {
    let repo = Repo::new(name);
    for f in ["src/a.rs", "src/b.rs", "src/c.rs", "src/x.rs"] {
        std::fs::remove_file(repo.root.join(f)).unwrap();
    }
    repo.write(".doctrack/features/auth.md", FEATURE);
    for i in 0..n {
        repo.write(
            &format!(".doctrack/components/auth/part-{i}.md"),
            &note(
                &format!("Part {i}"),
                &format!("n{i}"),
                !failing.contains(&i),
            ),
        );
        repo.write(&format!("src/n{i}.rs"), TEN_LINES);
    }
    repo.write(
        &format!(".doctrack/{CONFIG_FILE}"),
        &format!("[reconcile]\nrules_version = \"{}\"\n", rules_version()),
    );
    commit(&repo, "seed vault");
    repo
}

fn plan(repo: &Repo) -> Value {
    json_ok(&repo.doctrack(&["--json", "reconcile", "plan", "--full"]))
}

fn next(repo: &Repo) -> Value {
    json_ok(&repo.doctrack(&["--json", "reconcile", "next", "--yes"]))
}

fn done(repo: &Repo, args: &[&str]) -> (bool, Value) {
    let mut all = vec!["--json", "reconcile", "done"];
    all.extend_from_slice(args);
    let out = repo.doctrack(&all);
    (out.status.success(), parse(&out))
}

fn read(repo: &Repo, rel: &str) -> String {
    std::fs::read_to_string(repo.root.join(".doctrack").join(rel)).unwrap()
}

fn plan_file(repo: &Repo) -> Value {
    serde_json::from_str(&read(repo, PLAN_FILE)).unwrap()
}

#[test]
fn the_first_batch_waits_for_a_yes() {
    let repo = seed("rp-confirm", 2, &[0]);
    plan(&repo);
    let out = repo.doctrack(&["--json", "reconcile", "next"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    let h = parse(&out);
    assert_eq!(h["status"], "confirm");
    assert_eq!(h["estimate"]["batches"], 1);
    assert_eq!(plan_file(&repo)["batches"][0]["status"], "pending");
    assert!(
        !read(&repo, "components/auth/part-0.md").contains("[!abstract]"),
        "nothing changes before the yes"
    );

    let out = repo.doctrack(&["reconcile", "next"]);
    assert!(text(&out.stdout).contains("reconcile next --yes"));

    let h = next(&repo);
    assert_eq!(h["status"], "batch");
    assert_eq!(h["batch"]["id"], "b01");
    assert_eq!(h["notes"][0]["path"], "components/auth/part-0.md");
    assert_eq!(h["notes"][0]["glance_drafted"], true);
    assert!(
        h["rules"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "at-a-glance")
    );
    assert_eq!(plan_file(&repo)["batches"][0]["status"], "in_progress");

    // Asking again hands out the same batch.
    let again = json_ok(&repo.doctrack(&["--json", "reconcile", "next"]));
    assert_eq!(again["batch"]["id"], "b01");
    assert_eq!(again["resumed"], true);
}

#[test]
fn a_full_pass_records_scores_the_log_and_the_last_pass() {
    // 13 failing notes: batches of 10 and 3.
    let failing: Vec<usize> = (0..13).collect();
    let repo = seed("rp-full", 13, &failing);
    let p = plan(&repo);
    let before = p["score"].as_f64().unwrap();

    let h = next(&repo);
    assert_eq!(h["batch"]["id"], "b01");
    // The drafted box from the summary already passes; the agent keeps it.
    let note = read(&repo, "components/auth/part-0.md");
    assert!(note.contains(
        "# Part 0\n\n> [!abstract] At a glance\n> Handles Part 0. Part of [[features/auth|auth]].\n\n## Overview"
    ));
    let (ok, r) = done(&repo, &["b01"]);
    assert!(ok, "{r}");
    assert!(r["score_after"].as_f64().unwrap() > before);
    assert_eq!(r["batches_left"], 1);
    commit(&repo, "reconcile b01");

    // No second yes is needed once the pass has started.
    let h = json_ok(&repo.doctrack(&["--json", "reconcile", "next"]));
    assert_eq!(h["batch"]["id"], "b02");
    let (ok, r) = done(&repo, &["b02"]);
    assert!(ok, "{r}");
    assert_eq!(r["pass_finished"], true);
    commit(&repo, "reconcile b02");

    let cfg = read(&repo, CONFIG_FILE);
    assert!(cfg.contains(&format!("rules_version = \"{}\"", rules_version())));
    assert!(cfg.contains("last_pass_date = "));
    assert!(cfg.contains("last_pass_commit = "));

    let log: Value = serde_json::from_str(&read(&repo, LOG_FILE)).unwrap();
    assert_eq!(log["batches"].as_array().unwrap().len(), 2);
    assert_eq!(log["score_before"].as_f64().unwrap(), before);
    assert_eq!(
        log["batches"][0]["glance_drafted"]
            .as_array()
            .unwrap()
            .len(),
        10
    );

    let out = repo.doctrack(&["reconcile", "report"]);
    let md = text(&out.stdout);
    assert!(md.contains("## Reconcile pass"), "{md}");
    assert!(
        md.contains("| b01 | features/auth | shape | 10 | at-a-glance |"),
        "{md}"
    );
    assert!(md.contains("Revert a batch's commit to drop it."));

    let h = json_ok(&repo.doctrack(&["--json", "reconcile", "next"]));
    assert_eq!(h["status"], "finished");
}

#[test]
fn done_refuses_a_lost_fact_until_it_has_a_reason() {
    let repo = seed("rp-lost", 2, &[0]);
    plan(&repo);
    next(&repo);
    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    let note = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, note.replace("| `n0_main` | src/n0.rs |\n", "")).unwrap();

    let (ok, r) = done(&repo, &["b01"]);
    assert!(!ok);
    let lost: Vec<String> = r["lost"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["fact"].as_str().unwrap().to_string())
        .collect();
    assert!(
        lost.contains(&"row:`n0_main` | src/n0.rs".to_string()),
        "{lost:?}"
    );
    assert!(lost.contains(&"code:n0_main".to_string()), "{lost:?}");
    assert_eq!(plan_file(&repo)["batches"][0]["status"], "in_progress");
    let out = repo.doctrack(&["reconcile", "done", "b01"]);
    assert!(text(&out.stdout).contains("--removed <fact> <reason>"));

    let (ok, r) = done(
        &repo,
        &[
            "b01",
            "--removed",
            "row:`n0_main` | src/n0.rs",
            "n0_main no longer exists",
            "--removed",
            "code:n0_main",
            "n0_main no longer exists",
        ],
    );
    assert!(ok, "{r}");
    let md = text(&repo.doctrack(&["reconcile", "report"]).stdout);
    assert!(md.contains("### Facts removed, with the reason"));
    assert!(md.contains("n0_main no longer exists"));
}

#[test]
fn a_fact_may_move_to_another_note() {
    let repo = seed("rp-move", 2, &[0]);
    plan(&repo);
    next(&repo);
    let a = repo.root.join(".doctrack/components/auth/part-0.md");
    let b = repo.root.join(".doctrack/components/auth/part-1.md");
    let row = "| `n0_main` | src/n0.rs |\n";
    std::fs::write(&a, std::fs::read_to_string(&a).unwrap().replace(row, "")).unwrap();
    let mut other = std::fs::read_to_string(&b).unwrap();
    other.push_str(row);
    other.push_str("\nSee `n0_main`.\n");
    std::fs::write(&b, other).unwrap();
    let (ok, r) = done(&repo, &["b01"]);
    assert!(ok, "{r}");
}

#[test]
fn done_refuses_placeholders_and_open_findings() {
    let repo = seed("rp-placeholder", 2, &[]);
    // A note with no summary and no box.
    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    let bare = note("Part 0", "n0", false).replace("summary: Handles Part 0.\n", "");
    std::fs::write(&path, &bare).unwrap();
    commit(&repo, "bare note");
    plan(&repo);
    next(&repo);
    let drafted = std::fs::read_to_string(&path).unwrap();
    assert!(drafted.contains(PLACEHOLDER));

    let (ok, r) = done(&repo, &["b01"]);
    assert!(!ok);
    assert_eq!(r["placeholders"][0], "components/auth/part-0.md");
    assert!(
        r["remaining"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["rule"] == "summary-missing")
    );

    let fixed = drafted
        .replace(
            &format!("{PLACEHOLDER}: say in one to three sentences what this note covers."),
            "Starts the part 0 job.",
        )
        .replace(
            "type: component\n",
            "type: component\nsummary: Starts the part 0 job.\n",
        );
    std::fs::write(&path, fixed).unwrap();
    let (ok, r) = done(&repo, &["b01"]);
    assert!(ok, "{r}");
}

#[test]
fn allow_findings_marks_a_batch_done_with_findings_open() {
    let repo = seed("rp-allow", 1, &[]);
    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    let long = format!("summary: {}\n", "word ".repeat(45).trim());
    std::fs::write(
        &path,
        note("Part 0", "n0", true).replace("summary: Handles Part 0.\n", &long),
    )
    .unwrap();
    commit(&repo, "long summary");
    plan(&repo);
    next(&repo);
    let (ok, _) = done(&repo, &["b01"]);
    assert!(!ok);
    let (ok, r) = done(&repo, &["b01", "--allow-findings"]);
    assert!(ok, "{r}");
    assert_eq!(r["remaining"][0]["rule"], "summary-length");
}

#[test]
fn code_work_gets_a_diff_and_deleted_files_are_dropped() {
    let repo = seed("rp-code", 2, &[]);
    // part-0 gains a file that is then deleted; part-1's code changes a lot.
    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    repo.write("src/gone.rs", TEN_LINES);
    std::fs::write(
        &path,
        note("Part 0", "n0", true).replace("  - src/n0.rs\n", "  - src/n0.rs\n  - src/gone.rs\n"),
    )
    .unwrap();
    commit(&repo, "gone file");
    repo.ok(&["rm", "-q", "src/gone.rs"]);
    repo.write("src/n1.rs", &TEN_LINES.replace("fn l", "pub fn changed_"));
    commit(&repo, "delete and change");

    let p = plan(&repo);
    let code: Vec<&Value> = p["batches"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["work"] == "code")
        .collect();
    assert_eq!(code.len(), 1, "{p}");

    let h = next(&repo);
    let n0 = h["notes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["path"] == "components/auth/part-0.md")
        .unwrap();
    assert_eq!(n0["refs_removed"][0], "src/gone.rs");
    assert!(
        !std::fs::read_to_string(&path)
            .unwrap()
            .contains("src/gone.rs")
    );
    let n1 = h["notes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["path"] == "components/auth/part-1.md")
        .unwrap();
    let diff = n1["diffs"][0]["diff"].as_str().unwrap();
    assert_eq!(n1["diffs"][0]["file"], "src/n1.rs");
    assert!(diff.contains("+pub fn changed_1"), "{diff}");
    assert!(
        !h["read_files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "src/n1.rs"),
        "a file with a diff isn't sent whole"
    );

    let (ok, r) = done(&repo, &["b01"]);
    assert!(ok, "{r}");
    let md = text(&repo.doctrack(&["reconcile", "report"]).stdout);
    assert!(md.contains("### References to deleted files"));
    assert!(md.contains("`src/gone.rs` dropped from components/auth/part-0.md"));
}

#[test]
fn a_new_notes_batch_is_done_when_every_file_has_a_note() {
    let repo = seed("rp-new", 1, &[]);
    repo.write("src/extra.rs", "pub fn extra() {}\n");
    commit(&repo, "undocumented");
    let p = plan(&repo);
    assert_eq!(p["batches"][0]["work"], "new");
    let h = next(&repo);
    assert_eq!(h["new_files"][0], "src/extra.rs");

    let (ok, r) = done(&repo, &["b01"]);
    assert!(!ok);
    assert_eq!(r["undocumented"][0], "src/extra.rs");

    repo.write(
        ".doctrack/components/auth/extra.md",
        &note("Extra", "extra", true).replace("`extra_main`", "`extra`"),
    );
    let (ok, r) = done(&repo, &["b01"]);
    assert!(ok, "{r}");
    let log: Value = serde_json::from_str(&read(&repo, LOG_FILE)).unwrap();
    assert_eq!(
        log["batches"][0]["new_notes"][0],
        "components/auth/extra.md"
    );
}

#[test]
fn done_needs_a_handed_out_batch() {
    let repo = seed("rp-errors", 2, &[0]);
    plan(&repo);
    let out = repo.doctrack(&["reconcile", "done", "b01"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("hasn't been handed out"));
    let out = repo.doctrack(&["reconcile", "done", "b99"]);
    assert!(text(&out.stderr).contains("no batch `b99`"));
    let out = repo.doctrack(&["reconcile", "done"]);
    assert_eq!(out.status.code(), Some(2));
    let out = repo.doctrack(&["reconcile", "done", "b01", "--removed", "code:x"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn next_needs_a_plan() {
    let repo = seed("rp-noplan", 1, &[]);
    let out = repo.doctrack(&["reconcile", "next", "--yes"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("reconcile plan"));
}

#[test]
fn score_falls_when_notes_fail_and_facts_compares_a_copy() {
    let repo = seed("rp-score", 4, &[]);
    let clean = json_ok(&repo.doctrack(&["--json", "reconcile", "score"]));
    assert_eq!(clean["notes"], 5);
    assert!(clean["score"].as_f64().unwrap() <= 100.0);
    assert_eq!(clean["rules"]["at-a-glance"], 100);

    let copy = repo.root.with_file_name(format!(
        "{}-copy",
        repo.root.file_name().unwrap().to_string_lossy()
    ));
    let _ = std::fs::remove_dir_all(&copy);
    std::fs::create_dir_all(copy.join("components/auth")).unwrap();
    std::fs::copy(
        repo.root.join(".doctrack/components/auth/part-0.md"),
        copy.join("components/auth/part-0.md"),
    )
    .unwrap();

    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    std::fs::write(
        &path,
        note("Part 0", "n0", false).replace("| `n0_main` | src/n0.rs |\n", ""),
    )
    .unwrap();
    let worse = json_ok(&repo.doctrack(&["--json", "reconcile", "score"]));
    assert!(worse["score"].as_f64().unwrap() < clean["score"].as_f64().unwrap());
    assert_eq!(worse["rules"]["at-a-glance"], 80);

    let out = repo.doctrack(&[
        "--json",
        "reconcile",
        "facts",
        "--before",
        copy.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let lost = parse(&out);
    assert!(
        lost.as_array()
            .unwrap()
            .iter()
            .any(|l| l["fact"] == "row:`n0_main` | src/n0.rs")
    );
    let _ = std::fs::remove_dir_all(&copy);
}

#[test]
fn pointing_a_stale_reference_at_the_right_file_needs_no_reason() {
    let repo = seed("rp-repoint", 2, &[]);
    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    let good = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, good.replace("in `src/n0.rs`", "in `src/n0_old.rs`")).unwrap();
    commit(&repo, "stale reference");
    plan(&repo);
    let h = next(&repo);
    assert_eq!(h["batch"]["work"], "code", "{h}");
    std::fs::write(&path, &good).unwrap();
    let (ok, r) = done(&repo, &[h["batch"]["id"].as_str().unwrap()]);
    assert!(ok, "{r}");
    assert_eq!(r["lost"].as_array().unwrap().len(), 0);
}

#[test]
fn a_finished_pass_stays_finished_with_findings_left_open() {
    let repo = seed("rp-stays", 2, &[0]);
    plan(&repo);
    next(&repo);
    // Leave a finding the pass doesn't fix: a bullet over 60 words.
    let path = repo.root.join(".doctrack/components/auth/part-0.md");
    let mut t = std::fs::read_to_string(&path).unwrap();
    t.push_str(&format!("\n- {}\n", "word ".repeat(70).trim()));
    std::fs::write(&path, t).unwrap();
    let (ok, r) = done(&repo, &["b01", "--allow-findings"]);
    assert!(ok, "{r}");
    assert_eq!(r["pass_finished"], true);
    commit(&repo, "reconcile b01");
    let h = json_ok(&repo.doctrack(&["--json", "reconcile", "next", "--yes"]));
    assert_eq!(h["status"], "finished", "next never starts a new pass: {h}");
    assert_eq!(plan_file(&repo)["batches"][0]["status"], "done");
}
