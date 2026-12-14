//! One real git merge per row of the conflict table in the 4.2 design.
//!
//! Each test builds a repo with doctrack's git hooks and merge driver, commits
//! a base vault, changes it on two branches and merges `feature` into `main`.
//! Every case checks that no note ends up with git conflict markers, and that
//! the result is what the table says: merged, a conflict block with a ledger
//! entry, or a stop for an agent to settle.

mod common;

use common::*;

#[test]
fn row1_version_and_date_take_the_higher() {
    let repo = Repo::new("version");
    let out = repo.merge(
        |r| r.edit(NOTE, "2026-12-01", "2026-12-10"),
        |r| {
            r.edit(NOTE, "4.0.0", "4.2.0");
            r.edit(NOTE, "2026-12-01", "2026-12-09");
        },
    );
    assert_merged(&out);
    let note = repo.read(NOTE);
    assert!(note.contains("doctrack_version: \"4.2.0\""));
    assert!(note.contains("last_updated: \"2026-12-10\""));
    assert!(repo.ledger().is_empty());
    repo.assert_no_markers();
}

#[test]
fn row2_status_takes_the_more_cautious() {
    let repo = Repo::new("status");
    let out = repo.merge(
        |r| r.edit(NOTE, "doctrack/status/active", "doctrack/status/draft"),
        |r| r.edit(NOTE, "doctrack/status/active", "doctrack/status/deprecated"),
    );
    assert_merged(&out);
    let note = repo.read(NOTE);
    assert!(note.contains("doctrack/status/deprecated"));
    assert!(!note.contains("doctrack/status/draft"));
    assert!(
        text(&out.stderr).contains("more cautious"),
        "{}",
        text(&out.stderr)
    );
    assert!(repo.ledger().is_empty());
}

#[test]
fn row3_list_fields_union_and_honor_deletions() {
    let repo = Repo::new("lists");
    let out = repo.merge(
        |r| {
            r.edit(NOTE, "  - src/b.rs\n", "  - src/b.rs\n  - src/x.rs\n");
            r.edit(
                NOTE,
                "  - doctrack/audience/agent\n",
                "  - doctrack/audience/agent\n  - doctrack/package/core\n",
            );
        },
        |r| r.edit(NOTE, "  - src/b.rs\n", "  - src/c.rs\n"),
    );
    assert_merged(&out);
    let note = repo.read(NOTE);
    assert!(
        note.contains("  - src/a.rs\n  - src/c.rs\n  - src/x.rs\n"),
        "{note}"
    );
    assert!(!note.contains("src/b.rs"));
    assert!(note.contains("doctrack/package/core"));
}

#[test]
fn row4_a_section_changed_on_one_side_takes_that_side() {
    let repo = Repo::new("one-side");
    let out = repo.merge(
        |r| r.edit(NOTE, "Base details.", "Feature details."),
        |r| r.edit(NOTE, "Base overview.", "Main overview."),
    );
    assert_merged(&out);
    let note = repo.read(NOTE);
    assert!(note.contains("Main overview.") && note.contains("Feature details."));
    assert!(repo.ledger().is_empty());
}

#[test]
fn row5_lines_both_sides_added_are_all_kept() {
    let repo = Repo::new("both-added");
    let out = repo.merge(
        |r| {
            r.edit(
                NOTE,
                "- `login` checks the password\n",
                "- `login` checks the password\n- `revoke` ends every session\n- `refresh` renews the token\n",
            )
        },
        |r| {
            r.edit(
                NOTE,
                "- `login` checks the password\n",
                "- `login` checks the password\n- `refresh` renews the token\n",
            )
        },
    );
    assert_merged(&out);
    let note = repo.read(NOTE);
    assert_eq!(note.matches("`refresh` renews the token").count(), 1);
    assert!(note.find("`refresh`").unwrap() < note.find("`revoke`").unwrap());
    assert!(repo.ledger().is_empty());
}

#[test]
fn row6_rows_merge_by_key_and_a_changed_row_gets_a_block() {
    let repo = Repo::new("rows");
    let out = repo.merge(
        |r| {
            r.edit(NOTE, "| Checks the password |", "| Verifies credentials |");
            r.edit(
                NOTE,
                "| `logout` | src/a.rs | Clears the session |\n",
                "| `logout` | src/a.rs | Clears the session |\n| `revoke` | src/b.rs | Ends every session |\n",
            );
        },
        |r| {
            r.edit(NOTE, "| Checks the password |", "| Checks the password hash |");
            r.edit(
                NOTE,
                "| `logout` | src/a.rs | Clears the session |\n",
                "| `logout` | src/a.rs | Clears the session |\n| `refresh` | src/b.rs | Renews the token |\n",
            );
        },
    );
    assert_merged(&out);
    repo.assert_no_markers();
    let note = repo.read(NOTE);
    assert!(note.contains("| `refresh` |") && note.contains("| `revoke` |"));
    assert!(note.contains("| `login` | src/a.rs | Checks the password hash |"));
    assert_eq!(repo.assert_blocks_have_entries(NOTE), 1);
    let ledger = repo.ledger();
    assert_eq!(ledger[0].part, "row:Key Symbols:login");
    assert_eq!(ledger[0].rule, "row");
    assert_eq!(ledger[0].note, "features/auth.md");

    // validate warns about the open block and doesn't fail.
    let v = repo.doctrack(&["validate", "--all"]);
    assert!(v.status.success(), "{}", text(&v.stdout));
    assert!(
        text(&v.stdout).contains("OPEN CONFLICT"),
        "{}",
        text(&v.stdout)
    );

    // The next commit takes the ledger with it.
    repo.write("src/c.rs", "pub fn g() {}\n");
    repo.commit("next");
    let tracked = repo.ok(&["ls-files", ".doctrack/.conflicts"]);
    assert!(text(&tracked.stdout).contains(&format!("{}.json", ledger[0].id)));
}

#[test]
fn row7_prose_and_fields_both_rewrote_keep_both_versions() {
    let repo = Repo::new("prose");
    let out = repo.merge(
        |r| {
            r.edit(NOTE, "with a password.", "with a passkey.");
            r.edit(NOTE, "Base overview.", "Feature overview.");
        },
        |r| {
            r.edit(NOTE, "with a password.", "with a password and a code.");
            r.edit(NOTE, "Base overview.", "Main overview.");
        },
    );
    assert_merged(&out);
    repo.assert_no_markers();
    let note = repo.read(NOTE);
    assert!(note.contains("summary: Signs people in with a password and a code.\n"));
    assert_eq!(repo.assert_blocks_have_entries(NOTE), 2);
    let parts: Vec<String> = repo.ledger().into_iter().map(|e| e.part).collect();
    assert!(parts.contains(&"field:summary".to_string()));
    assert!(parts.contains(&"section:Overview".to_string()));
    assert!(text(&out.stderr).contains("kept 2 conflict(s)"));
}

#[test]
fn row8_generated_notes_are_never_merged_as_text() {
    let repo = Repo::new("generated");
    repo.edit(
        NOTE,
        "summary: Signs people in with a password.\n",
        "summary: Signs people in with a password.\ngenerated: true\ngenerated_hash: sha256:base\n",
    );
    repo.commit("make generated");
    let out = repo.merge(
        |r| {
            r.edit(NOTE, "Base details.", "Feature rebuild.");
            r.edit(NOTE, "sha256:base", "sha256:feature");
        },
        |r| {
            r.edit(NOTE, "Base overview.", "Main rebuild.");
            r.edit(NOTE, "sha256:base", "sha256:main");
        },
    );
    assert_merged(&out);
    let note = repo.read(NOTE);
    assert!(note.contains("Main rebuild.") && !note.contains("Feature rebuild."));
    assert!(note.contains("generated_hash: sha256:main"));
    assert!(parse_conflict_blocks(&note).is_empty());
    let ledger = repo.ledger();
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0].rule, "generated");
    assert!(ledger[0].theirs.text.contains("Feature rebuild."));
}

#[test]
fn row9_delete_against_edit_stops_with_the_edit_kept() {
    // Git treats this as a tree conflict and never runs the driver. The
    // merge stops and the edited note stays in the working tree for an
    // agent to check against the code.
    let repo = Repo::new("modify-delete");
    let out = repo.merge(
        |r| r.edit(NOTE, "Base details.", "Feature details."),
        |r| {
            r.ok(&["rm", "-q", NOTE]);
        },
    );
    assert!(!out.status.success());
    assert!(
        text(&out.stdout).contains("modify/delete"),
        "{}",
        text(&out.stdout)
    );
    assert!(repo.read(NOTE).contains("Feature details."));
    repo.assert_no_markers();
}

#[test]
fn row10_two_renames_stop_with_both_names_kept() {
    let repo = Repo::new("rename-rename");
    let out = repo.merge(
        |r| {
            r.ok(&["mv", NOTE, ".doctrack/features/sign-in.md"]);
        },
        |r| {
            r.ok(&["mv", NOTE, ".doctrack/features/login.md"]);
        },
    );
    assert!(!out.status.success());
    assert!(
        text(&out.stdout).contains("rename/rename"),
        "{}",
        text(&out.stdout)
    );
    assert!(repo.root.join(".doctrack/features/sign-in.md").exists());
    assert!(repo.root.join(".doctrack/features/login.md").exists());
    repo.assert_no_markers();
}

#[test]
fn row11_both_sides_adding_one_note_keep_both_versions() {
    let repo = Repo::new("add-add");
    let new_note = |overview: &str, tag: &str| {
        format!(
            "---\ntype: feature\nfiles:\n  - src/c.rs\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n{tag}---\n# Billing\n\n## Overview\n\n{overview}\n\n## Files\n\n- `src/c.rs`\n"
        )
    };
    let out = repo.merge(
        |r| {
            r.write(
                ".doctrack/features/billing.md",
                &new_note("Feature overview.", "  - doctrack/package/core\n"),
            )
        },
        |r| {
            r.write(
                ".doctrack/features/billing.md",
                &new_note("Main overview.", ""),
            )
        },
    );
    assert_merged(&out);
    repo.assert_no_markers();
    let rel = ".doctrack/features/billing.md";
    let note = repo.read(rel);
    assert!(note.contains("doctrack/package/core"));
    assert_eq!(repo.assert_blocks_have_entries(rel), 1);
    let ledger = repo.ledger();
    assert_eq!(ledger[0].rule, "add-add");
    assert_eq!(ledger[0].base, None);
}

#[test]
fn row12_two_new_notes_for_the_same_code_get_a_warning() {
    let repo = Repo::new("duplicate");
    let note = |title: &str| {
        format!(
            "---\ntype: feature\nfiles:\n  - src/x.rs\n  - src/c.rs\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# {title}\n\nCovers `src/x.rs`.\n"
        )
    };
    let out = repo.merge(
        |r| r.write(".doctrack/features/exporter.md", &note("Exporter")),
        |r| r.write(".doctrack/features/export.md", &note("Export")),
    );
    assert_merged(&out);
    let v = repo.doctrack(&["validate", "--all"]);
    let report = text(&v.stdout);
    assert!(report.contains("DUPLICATE NOTE"), "{report}");
    assert!(report.contains("features/exporter.md"), "{report}");
}
