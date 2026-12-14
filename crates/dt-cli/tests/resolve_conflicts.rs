//! `doctrack resolve` on conflicts left by real git merges: the queue's JSON,
//! applying and deferring a choice, the flag lifecycle on a fixed clock, and
//! refresh settling a conflict once the code matches one side.

mod common;

use std::process::Output;

use common::*;
use serde_json::Value;

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "not JSON ({e}):\n{}\n{}",
            text(&out.stdout),
            text(&out.stderr)
        )
    })
}

fn ok(out: Output) -> Output {
    assert!(
        out.status.success(),
        "{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    out
}

/// Both branches rewrite the Overview, so the merge keeps a prose block.
fn prose_conflict(name: &str, ours: &str, theirs: &str) -> Repo {
    let repo = Repo::new(name);
    let (o, t) = (ours.to_string(), theirs.to_string());
    let out = repo.merge(
        move |r| r.edit(NOTE, "Base overview.", &t),
        move |r| r.edit(NOTE, "Base overview.", &o),
    );
    assert_merged(&out);
    repo.assert_no_markers();
    assert_eq!(repo.ledger().len(), 1);
    repo
}

fn only_id(repo: &Repo) -> String {
    let ledger = repo.ledger();
    assert_eq!(ledger.len(), 1, "{ledger:?}");
    ledger[0].id.clone()
}

#[test]
fn list_json_has_a_fixed_shape_and_every_location_exists() {
    let repo = prose_conflict(
        "list",
        "Sessions live in `src/a.rs`, see `refresh_token`.",
        "Sessions live in `src/b.rs`.",
    );
    repo.write(
        "src/a.rs",
        "pub fn f() {}\n\npub fn refresh_token() {\n    f();\n}\n",
    );
    let q = json(&ok(repo.doctrack(&["--json", "resolve", "--list"])));

    let mut top: Vec<&str> = q.as_object().unwrap().keys().map(String::as_str).collect();
    top.sort();
    assert_eq!(
        top,
        [
            "closed_by_hand",
            "conflicts",
            "ledger_errors",
            "schema",
            "tree_conflicts",
            "vault_exists"
        ]
    );
    assert_eq!(q["schema"], 1);
    let c = &q["conflicts"][0];
    let mut keys: Vec<&str> = c.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "age_days",
            "attempts",
            "base",
            "block",
            "code",
            "created",
            "deferrals",
            "id",
            "needs_decision",
            "note",
            "ours",
            "part",
            "part_title",
            "reason",
            "rebuilt",
            "rule",
            "status",
            "theirs"
        ]
    );
    assert_eq!(c["part"], "section:Overview");
    assert_eq!(c["status"], "open");
    assert_eq!(c["base"], "Base overview.\n");
    assert_eq!(c["ours"]["label"], "main");
    assert_eq!(c["theirs"]["label"], "feature");

    // The block's lines hold the block.
    let block = &c["block"];
    let note = repo.read(block["path"].as_str().unwrap());
    let lines: Vec<&str> = note.lines().collect();
    let (s, e) = (
        block["start_line"].as_u64().unwrap() as usize,
        block["end_line"].as_u64().unwrap() as usize,
    );
    assert!(lines[s - 1].starts_with("<!-- doctrack:conflict"));
    assert!(lines[e - 1].starts_with("<!-- /doctrack:conflict"));

    // Every code location exists and its lines are inside the file.
    let code = c["code"].as_array().unwrap();
    let names: Vec<&str> = code.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"src/a.rs") && names.contains(&"src/b.rs"));
    assert!(names.contains(&"refresh_token"), "{code:?}");
    for r in code {
        let file = repo.read(r["path"].as_str().unwrap());
        let n = file.lines().count();
        let (s, e) = (
            r["start_line"].as_u64().unwrap(),
            r["end_line"].as_u64().unwrap(),
        );
        assert!(s >= 1 && s <= e && e as usize <= n, "{r}");
    }
    let sym = code.iter().find(|r| r["name"] == "refresh_token").unwrap();
    assert_eq!(sym["side"], "ours");
    // The index records the line of a symbol's name, not its whole body yet.
    assert_eq!(sym["start_line"], 3);

    let plain = text(&ok(repo.doctrack(&["resolve", "--list"])).stdout);
    assert!(plain.contains(".doctrack/features/auth.md:"), "{plain}");
    assert!(plain.contains("src/a.rs:3"), "{plain}");
}

#[test]
fn list_rebuilds_a_missing_entry_and_drops_one_settled_by_hand() {
    let repo = prose_conflict("rebuild", "Main overview.", "Feature overview.");
    let id = only_id(&repo);
    let entry = repo.root.join(format!(".doctrack/.conflicts/{id}.json"));
    std::fs::remove_file(&entry).unwrap();

    let q = json(&ok(repo.doctrack(&["--json", "resolve", "--list"])));
    assert_eq!(q["conflicts"][0]["rebuilt"], true);
    assert_eq!(q["conflicts"][0]["base"], Value::Null);
    assert!(entry.exists());
    assert_eq!(repo.ledger()[0].ours.label, "main");

    // Settle the block by hand: the next list removes its entry.
    let note = repo.read(NOTE);
    let start = note.find("<!-- doctrack:conflict").unwrap();
    let close = note.find("<!-- /doctrack:conflict").unwrap();
    let end = close + note[close..].find("-->\n").unwrap() + 4;
    repo.write(
        NOTE,
        &format!("{}Main overview.\n{}", &note[..start], &note[end..]),
    );
    let q = json(&ok(repo.doctrack(&["--json", "resolve", "--list"])));
    assert_eq!(q["conflicts"].as_array().unwrap().len(), 0);
    assert_eq!(q["closed_by_hand"].as_array().unwrap().len(), 1);
    assert!(!entry.exists());
}

#[test]
fn list_shows_notes_git_left_unmerged() {
    let repo = Repo::new("tree");
    let out = repo.merge(
        |r| {
            std::fs::remove_file(r.root.join(NOTE)).unwrap();
        },
        |r| r.edit(NOTE, "Base details.", "Main details."),
    );
    assert!(!out.status.success());
    let q = json(&ok(repo.doctrack(&["--json", "resolve", "--list"])));
    assert_eq!(q["tree_conflicts"][0], NOTE);
}

#[test]
fn apply_refuses_a_choice_that_drops_a_fact_until_it_is_named() {
    let repo = prose_conflict(
        "apply",
        "Main overview.",
        "Feature overview with `revoke_all`.",
    );
    let id = only_id(&repo);
    let before = repo.read(NOTE);

    let out = repo.doctrack(&["--json", "resolve", "--apply", &id, "--take", "ours"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    let r = json(&out);
    assert_eq!(r["applied"], false);
    assert_eq!(r["missing"][0], "code:revoke_all");
    assert_eq!(repo.read(NOTE), before);
    assert_eq!(repo.ledger()[0].attempts, 1);

    // Naming the fact without a reason is a usage error.
    let out = repo.doctrack(&[
        "resolve",
        "--apply",
        &id,
        "--take",
        "ours",
        "--drop",
        "code:revoke_all",
    ]);
    assert!(!out.status.success());

    let r = json(&ok(repo.doctrack(&[
        "--json",
        "resolve",
        "--apply",
        &id,
        "--take",
        "ours",
        "--drop",
        "code:revoke_all",
        "--reason",
        "revoke_all was removed from the code",
    ])));
    assert_eq!(r["applied"], true);
    let note = repo.read(NOTE);
    assert!(
        note.contains("## Overview\n\nMain overview.\n\n## Details"),
        "{note}"
    );
    assert!(parse_conflict_blocks(&note).is_empty());
    assert!(repo.ledger().is_empty());
    let v = text(&ok(repo.doctrack(&["validate", "--all", "--strict"])).stdout);
    assert!(!v.contains("OPEN CONFLICT"), "{v}");
}

#[test]
fn apply_writes_merged_text_rows_and_fields_where_they_belong() {
    // Merged text from a file keeps both sides' facts.
    let repo = prose_conflict(
        "text",
        "Main overview with `login`.",
        "Feature overview with `logout`.",
    );
    let id = only_id(&repo);
    repo.write("merged.txt", "Overview with `login` and `logout`.\n");
    ok(repo.doctrack(&["resolve", "--apply", &id, "--text", "merged.txt"]));
    assert!(
        repo.read(NOTE)
            .contains("## Overview\n\nOverview with `login` and `logout`.\n")
    );

    // A row: theirs replaces the row the merge kept, once ours is named as dropped.
    let repo = Repo::new("apply-row");
    let out = repo.merge(
        |r| r.edit(NOTE, "| Checks the password |", "| Verifies credentials |"),
        |r| {
            r.edit(
                NOTE,
                "| Checks the password |",
                "| Checks the password hash |",
            )
        },
    );
    assert_merged(&out);
    let id = only_id(&repo);
    let refused = json(&repo.doctrack(&["--json", "resolve", "--apply", &id, "--take", "theirs"]));
    let drop = refused["missing"][0].as_str().unwrap().to_string();
    assert!(drop.starts_with("row:"), "{refused}");
    ok(repo.doctrack(&[
        "resolve",
        "--apply",
        &id,
        "--take",
        "theirs",
        "--drop",
        &drop,
        "--reason",
        "the code verifies credentials",
    ]));
    let note = repo.read(NOTE);
    assert!(
        note.contains("| `login` | src/a.rs | Verifies credentials |"),
        "{note}"
    );
    assert!(!note.contains("Checks the password hash"));
    assert!(parse_conflict_blocks(&note).is_empty());

    // A field: theirs goes into the frontmatter.
    let repo = Repo::new("apply-field");
    let out = repo.merge(
        |r| r.edit(NOTE, "with a password.", "with a passkey."),
        |r| r.edit(NOTE, "with a password.", "with a password and a code."),
    );
    assert_merged(&out);
    let id = only_id(&repo);
    ok(repo.doctrack(&["resolve", "--apply", &id, "--take", "theirs"]));
    let note = repo.read(NOTE);
    assert!(
        note.contains("summary: Signs people in with a passkey.\n"),
        "{note}"
    );
    assert!(parse_conflict_blocks(&note).is_empty());
    ok(repo.doctrack(&["validate", "--all", "--strict"]));
}

#[test]
fn defer_keeps_it_open_and_counts_an_attempt() {
    let repo = prose_conflict("defer", "Main overview.", "Feature overview.");
    let id = only_id(&repo);
    let r = json(&ok(repo.doctrack_at(
        "2026-12-14T10:00:00Z",
        &[
            "--json",
            "resolve",
            "--defer",
            &id,
            "--note",
            "waiting on the auth rewrite",
        ],
    )));
    assert_eq!(r["attempts"], 1);
    let e = &repo.ledger()[0];
    assert_eq!(e.deferrals[0].date, "2026-12-14");
    assert_eq!(e.deferrals[0].note, "waiting on the auth rewrite");
    assert!(!parse_conflict_blocks(&repo.read(NOTE)).is_empty());
    let out = repo.doctrack(&["resolve", "--defer", &id]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn flags_escalate_after_fourteen_days_or_three_attempts() {
    let repo = prose_conflict("flag", "Main overview.", "Feature overview.");
    let id = only_id(&repo);
    let created = repo.ledger()[0].created.clone();
    let created = chrono::DateTime::parse_from_rfc3339(&created).unwrap();
    let at = |days: i64| (created + chrono::Duration::days(days)).to_rfc3339();

    ok(repo.doctrack(&[
        "resolve",
        "--flag",
        &id,
        "--reason",
        "two designs, no code yet",
    ]));
    assert!(repo.read(NOTE).contains("doctrack/status/conflicted"));
    assert_eq!(repo.ledger()[0].status, "flagged");

    // Day 13: open, not escalated.
    let v = text(&ok(repo.doctrack_at(&at(13), &["validate", "--all"])).stdout);
    assert!(
        v.contains("OPEN CONFLICT") && !v.contains("NEEDS A DECISION"),
        "{v}"
    );

    // Day 14: escalated in validate and refresh.
    let v = text(&ok(repo.doctrack_at(&at(14), &["validate", "--all"])).stdout);
    assert!(v.contains("NEEDS A DECISION"), "{v}");
    let r = json(&ok(repo.doctrack_at(&at(14), &["--json", "refresh"])));
    assert_eq!(r["conflicts_needing_decision"][0]["id"], id.as_str());
    assert_eq!(r["open_conflicts"], 1);
    let q = json(&ok(
        repo.doctrack_at(&at(14), &["--json", "resolve", "--list"])
    ));
    assert_eq!(q["conflicts"][0]["needs_decision"], true);

    // Three attempts escalate it on day 1 too.
    for _ in 0..3 {
        ok(repo.doctrack_at(&at(1), &["resolve", "--defer", &id, "--note", "not yet"]));
    }
    let v = text(&ok(repo.doctrack_at(&at(1), &["validate", "--all"])).stdout);
    assert!(v.contains("NEEDS A DECISION"), "{v}");

    // Settling the last flag takes the tag off.
    let r = json(&ok(repo.doctrack(&[
        "--json", "resolve", "--apply", &id, "--take", "theirs",
    ])));
    assert_eq!(r["cleared_flag"], true);
    let note = repo.read(NOTE);
    assert!(!note.contains("conflicted"), "{note}");
    assert!(note.contains("doctrack/status/active"));
    ok(repo.doctrack(&["validate", "--all", "--strict"]));
}

#[test]
fn refresh_settles_a_conflict_once_the_code_matches_one_side() {
    // Each branch adds its own store file and describes it.
    let repo = Repo::new("auto-path");
    let out = repo.merge(
        |r| {
            r.write("src/legacy_store.rs", "pub fn open() {}\n");
            r.edit(
                NOTE,
                "Base overview.",
                "Sessions live in `src/legacy_store.rs`.",
            );
        },
        |r| {
            r.write("src/session_store.rs", "pub fn open() {}\n");
            r.edit(
                NOTE,
                "Base overview.",
                "Sessions live in `src/session_store.rs`.",
            );
        },
    );
    assert_merged(&out);
    // Both files exist: the code can't tell, so refresh leaves it open.
    let r = json(&ok(repo.doctrack(&["--json", "refresh"])));
    assert_eq!(r["conflicts_settled"].as_array().unwrap().len(), 0);
    assert_eq!(r["open_conflicts"], 1);

    std::fs::remove_file(repo.root.join("src/legacy_store.rs")).unwrap();
    let r = json(&ok(repo.doctrack(&["--json", "refresh"])));
    assert_eq!(r["conflicts_settled"][0]["kept"], "ours");
    assert_eq!(r["open_conflicts"], 0);
    let note = repo.read(NOTE);
    assert!(
        note.contains("Sessions live in `src/session_store.rs`."),
        "{note}"
    );
    assert!(!note.contains("legacy_store"));
    assert!(repo.ledger().is_empty());

    // The same with symbols, through `resolve --auto`, keeping theirs.
    let repo = prose_conflict(
        "auto-symbol",
        "Tokens renew in `renew_session`.",
        "Tokens renew in `refresh_token`.",
    );
    repo.write("src/b.rs", "pub fn refresh_token() {}\n");
    let r = json(&ok(repo.doctrack(&["--json", "resolve", "--auto"])));
    assert_eq!(r["cleared"][0]["kept"], "theirs");
    assert!(repo.read(NOTE).contains("Tokens renew in `refresh_token`."));

    // Plain words never decide it.
    let repo = prose_conflict(
        "auto-words",
        "It returns `true`.",
        "It returns `false` via `check_password`.",
    );
    repo.write("src/b.rs", "pub fn check_password() {}\n");
    let r = json(&ok(repo.doctrack(&["--json", "resolve", "--auto"])));
    assert_eq!(r["cleared"].as_array().unwrap().len(), 0);
}

#[test]
fn a_symbol_name_still_resolves_a_symbol() {
    let repo = Repo::new("symbol");
    repo.write("src/a.rs", "pub fn login() {}\n");
    let out = ok(repo.doctrack(&["--json", "resolve", "login"]));
    assert!(text(&out.stdout).contains("src/a.rs"));
}

#[test]
fn a_file_named_only_inside_a_conflict_is_not_stale() {
    // Ours deletes src/c.rs; theirs names it in the Overview ours rewrote.
    // The merge commit must not be blocked by the deleted file, and the
    // reference is checked once the conflict is settled.
    let repo = Repo::new("stale-in-block");
    let out = repo.merge(
        |r| r.edit(NOTE, "Base overview.", "Sessions are kept in `src/c.rs`."),
        |r| {
            std::fs::remove_file(r.root.join("src/c.rs")).unwrap();
            r.edit(NOTE, "Base overview.", "Sessions are kept in memory.");
        },
    );
    assert_merged(&out);
    assert_eq!(repo.ledger().len(), 1);
    let v = repo.doctrack(&["validate", "--all"]);
    let report = text(&v.stdout);
    assert!(!report.contains("STALE"), "{report}");

    // Taking theirs brings the reference out of the block: now it is stale.
    let id = only_id(&repo);
    ok(repo.doctrack(&["resolve", "--apply", &id, "--take", "theirs"]));
    let v = repo.doctrack(&["validate", "--all"]);
    assert!(
        text(&v.stdout).contains("STALE: `src/c.rs`"),
        "{}",
        text(&v.stdout)
    );
}

#[test]
fn check_reports_a_lost_fact_and_honors_a_named_drop() {
    let repo = Repo::new("check");
    repo.write("base.md", "# N\n\n- `login` checks\n");
    repo.write("ours.md", "# N\n\n- `login` checks\n- `logout` ends\n");
    repo.write("theirs.md", "# N\n\n- `login` checks\n- `refresh` renews\n");
    repo.write("result.md", "# N\n\n- `login` checks\n- `logout` ends\n");

    let args = [
        "resolve",
        "--check",
        "base.md",
        "ours.md",
        "theirs.md",
        "result.md",
    ];
    let out = repo.doctrack(&args);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    assert!(
        text(&out.stdout).contains("MISSING"),
        "{}",
        text(&out.stdout)
    );

    let mut with_drop: Vec<&str> = vec!["--json"];
    with_drop.extend(args);
    with_drop.extend([
        "--drop",
        "bullet:`refresh` renews",
        "--drop",
        "code:refresh",
    ]);
    let report = json(&ok(repo.doctrack(&with_drop)));
    assert_eq!(report["missing"], serde_json::json!([]), "{report}");

    // No base: `-`.
    let out = repo.doctrack(&["resolve", "--check", "-", "ours.md", "ours.md", "ours.md"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}
