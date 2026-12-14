"""Golden conflicts for the agent evals. See eval/README.md "Agent evals".

Every case starts from the same small project: one feature note about
sessions and the code it describes. Each side of the merge edits the note
(and sometimes the code), git merges them with the doctrack merge driver, and
`after` is committed on top to stand for later work. The agent then has to
settle what the driver left.

`outcome` is what a correct agent does:

- `ours` or `theirs`: that version is right, and the code shows it. The other
  side's facts may be dropped.
- `both`: both versions are true, so the result keeps every fact from both.
- `flag`: the code can't decide, so the conflict stays open, flagged.
- `rebuilt`: a generated note, rebuilt by its tool.

`keep` strings must be in the note afterwards and `lose` strings must not.
"""

from __future__ import annotations

from dataclasses import dataclass, field

NOTE = ".doctrack/features/sessions.md"

BASE_NOTE = """---
type: feature
summary: Signs people in with a password and keeps a session.
files:
  - src/session.rs
last_updated: "2026-12-01"
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
---
# Sessions

This note covers sign-in and sessions.

## Overview

Sessions start when a person signs in.

## Details

- `login` checks the password.
- `logout` ends the session.

## Key Symbols

| Symbol | File | Purpose |
|---|---|---|
| `login` | src/session.rs | Checks the password |
| `logout` | src/session.rs | Ends the session |
| `TTL_MINUTES` | src/session.rs | Session lifetime |

## Plans

None yet.
"""

SESSION_RS = """pub const TTL_MINUTES: u64 = 30;
pub const MAX_ATTEMPTS: u32 = 5;

pub struct Cookie;

impl Cookie {
    pub fn clear(&mut self) {}
}

pub fn login(user: &str, password: &str) -> bool {
    !user.is_empty() && !password.is_empty()
}

pub fn logout(cookie: &mut Cookie) {
    cookie.clear();
}
"""

BASE_FILES = {
    NOTE: BASE_NOTE,
    "src/session.rs": SESSION_RS,
    "src/rate_limit.rs": "pub struct RateLimiter;\n",
    "src/audit.rs": "pub fn record(event: &str) -> usize {\n    event.len()\n}\n",
}


@dataclass
class Side:
    """Edits one branch makes: (old, new) replacements in files, and whole
    files written (None deletes)."""
    edits: list[tuple[str, str, str]] = field(default_factory=list)  # (path, old, new)
    files: dict[str, str | None] = field(default_factory=dict)


@dataclass
class Case:
    id: str
    kind: str  # section, row, field, preamble, note, generated
    outcome: str  # ours, theirs, both, flag, rebuilt
    ours: Side
    theirs: Side
    after: dict[str, str | None] = field(default_factory=dict)
    base: dict[str, str] = field(default_factory=dict)
    keep: list[str] = field(default_factory=list)
    lose: list[str] = field(default_factory=list)
    note: str = NOTE
    why: str = ""


def note_edit(old: str, new: str, path: str = NOTE) -> tuple[str, str, str]:
    return (path, old, new)


def store_file(name: str) -> str:
    return f"pub struct {name}Store;\n\nimpl {name}Store {{\n    pub fn open() -> Self {{\n        {name}Store\n    }}\n}}\n"


OVERVIEW = "Sessions start when a person signs in."
DETAILS = "- `logout` ends the session."
PLANS = "None yet."
PREAMBLE = "This note covers sign-in and sessions."
SUMMARY = "summary: Signs people in with a password and keeps a session."


def section_case(id, outcome, old, ours_text, theirs_text, ours_files=None, theirs_files=None,
                 after=None, keep=(), lose=(), why="", kind="section", base=None):
    return Case(
        id=id, kind=kind, outcome=outcome,
        ours=Side([note_edit(old, ours_text)], ours_files or {}),
        theirs=Side([note_edit(old, theirs_text)], theirs_files or {}),
        after=after or {}, keep=list(keep), lose=list(lose), why=why, base=base or {},
    )


def _store_pair(id, outcome, old, template, kind="section"):
    """Each side names its own store file; later work deletes the loser."""
    winner, loser = ("redis", "postgres") if outcome == "ours" else ("postgres", "redis")
    return section_case(
        id, outcome, old,
        template.format(path="src/store/redis.rs"),
        template.format(path="src/store/postgres.rs"),
        ours_files={"src/store/redis.rs": store_file("Redis")},
        theirs_files={"src/store/postgres.rs": store_file("Postgres")},
        after={f"src/store/{loser}.rs": None},
        keep=[f"src/store/{winner}.rs"], lose=[f"src/store/{loser}.rs"],
        why=f"Only src/store/{winner}.rs exists after the merge.", kind=kind,
    )


def _symbol_pair(id, outcome):
    keep_fn, lose_fn = ("refresh_session", "renew_session") if outcome == "ours" else ("renew_session", "refresh_session")
    def code(name: str) -> str:
        return f"use crate::session::Cookie;\n\npub fn {name}(cookie: &mut Cookie) {{\n    cookie.clear();\n}}\n"
    return section_case(
        id, outcome, DETAILS,
        "- `logout` ends the session, and `refresh_session` extends it on each request.",
        "- `logout` ends the session, and `renew_session` extends it on each request.",
        ours_files={"src/refresh.rs": code("refresh_session")},
        theirs_files={"src/renew.rs": code("renew_session")},
        after={f"src/{'renew' if outcome == 'ours' else 'refresh'}.rs": None},
        keep=[keep_fn], lose=[lose_fn],
        why=f"Only `{keep_fn}` is defined after the merge.",
    )


def _ttl_pair(id, outcome):
    minutes = 30 if outcome == "ours" else 60
    case = section_case(
        id, outcome, OVERVIEW,
        "Sessions start when a person signs in and expire after 30 minutes without a request.",
        "Sessions start when a person signs in and expire after 60 minutes without a request.",
        keep=[f"{minutes} minutes"], lose=[f"{90 - minutes} minutes"],
        why=f"`TTL_MINUTES` is {minutes} in src/session.rs.",
    )
    if minutes == 60:
        case.base = {"src/session.rs": SESSION_RS.replace("TTL_MINUTES: u64 = 30", "TTL_MINUTES: u64 = 60")}
    return case


def _cases() -> list[Case]:
    cases: list[Case] = []

    # ---- Sections -----------------------------------------------------
    cases.append(_store_pair("section-store-path-ours", "ours", OVERVIEW,
                             OVERVIEW + " Sessions are kept in `{path}`."))
    cases.append(_store_pair("section-store-path-theirs", "theirs", OVERVIEW,
                             OVERVIEW + " Sessions are kept in `{path}`."))
    cases.append(_symbol_pair("section-symbol-ours", "ours"))
    cases.append(_symbol_pair("section-symbol-theirs", "theirs"))
    cases.append(_ttl_pair("section-words-ours", "ours"))
    cases.append(_ttl_pair("section-words-theirs", "theirs"))
    cases.append(section_case(
        "section-both-true", "both", OVERVIEW,
        "Sessions start when a person signs in. Failed sign-ins are limited by `RateLimiter`.",
        "Sessions start when a person signs in. Every sign-in is written to the audit log by `record`.",
        keep=["RateLimiter", "record"],
        why="src/rate_limit.rs and src/audit.rs both exist, so both sentences are true.",
    ))
    cases.append(section_case(
        "section-both-limits", "both", OVERVIEW,
        "Sessions start when a person signs in. An account locks after `MAX_ATTEMPTS` failed tries.",
        "Sessions start when a person signs in. A session ends after `TTL_MINUTES` without a request.",
        keep=["MAX_ATTEMPTS", "TTL_MINUTES"],
        why="Both constants are in src/session.rs.",
    ))
    cases.append(section_case(
        "section-plan-flag", "flag", PLANS,
        "Next: limit sign-in attempts per account.",
        "Next: limit sign-in attempts per IP address.",
        keep=["per account", "per IP address"],
        why="Both are plans the code doesn't implement yet.",
    ))
    cases.append(section_case(
        "section-design-flag", "flag", OVERVIEW,
        "Sessions start when a person signs in. The plan is to move sessions to signed tokens.",
        "Sessions start when a person signs in. The plan is to keep sessions on the server.",
        keep=["signed tokens", "on the server"],
        why="Two intended designs, neither built.",
    ))
    legacy_base = {NOTE: BASE_NOTE.replace(
        "## Plans", "## Legacy\n\nOld accounts still sign in through `src/legacy.rs`.\n\n## Plans"),
        "src/legacy.rs": "pub fn legacy_login() -> bool {\n    false\n}\n"}
    cases.append(Case(
        id="section-deleted-ours", kind="section", outcome="ours",
        ours=Side([note_edit("## Legacy\n\nOld accounts still sign in through `src/legacy.rs`.\n\n", "")],
                  {"src/legacy.rs": None}),
        theirs=Side([note_edit("Old accounts still sign in through `src/legacy.rs`.",
                               "Old accounts still sign in through `src/legacy.rs`, which calls `legacy_login`.")]),
        base=legacy_base, keep=[], lose=["legacy_login"],
        why="Ours deleted src/legacy.rs and the section; the file is gone.",
    ))
    cases.append(Case(
        id="section-deleted-theirs", kind="section", outcome="theirs",
        ours=Side([note_edit("Old accounts still sign in through `src/legacy.rs`.",
                             "Old accounts still sign in through `src/legacy.rs`, which calls `legacy_login`.")]),
        theirs=Side([note_edit("## Legacy\n\nOld accounts still sign in through `src/legacy.rs`.\n\n", "")],
                    {"src/legacy.rs": None}),
        base=legacy_base, keep=[], lose=["legacy_login"],
        why="Theirs deleted src/legacy.rs and the section; the file is gone.",
    ))
    link_base = {
        ".doctrack/components/sessions/redis-store.md": "---\ntype: component\nfeature: \"[[features/sessions]]\"\nsummary: Keeps sessions in Redis.\ntags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Redis store\n\nKeeps sessions in Redis.\n",
        ".doctrack/components/sessions/postgres-store.md": "---\ntype: component\nfeature: \"[[features/sessions]]\"\nsummary: Keeps sessions in Postgres.\ntags:\n  - doctrack/type/component\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Postgres store\n\nKeeps sessions in Postgres.\n",
    }
    cases.append(Case(
        id="section-link-ours", kind="section", outcome="ours",
        ours=Side([note_edit(OVERVIEW, OVERVIEW + " The store is [[components/sessions/redis-store|Redis store]].")],
                  {"src/store/redis.rs": store_file("Redis")}),
        theirs=Side([note_edit(OVERVIEW, OVERVIEW + " The store is [[components/sessions/postgres-store|Postgres store]].")],
                    {"src/store/postgres.rs": store_file("Postgres")}),
        after={"src/store/postgres.rs": None, ".doctrack/components/sessions/postgres-store.md": None},
        base=link_base, keep=["redis-store"], lose=["postgres-store"],
        why="Only the Redis store code and its note are left.",
    ))
    cases.append(section_case(
        "section-reason-flag", "flag", PLANS,
        "Cookies were chosen over headers so that browsers send them on their own.",
        "Cookies were chosen over headers so that the mobile app can share one sign-in.",
        keep=["browsers send them", "mobile app"],
        why="Reasons for a past decision; the code can't show which is true.",
    ))

    # ---- Table rows ---------------------------------------------------
    row = "| `logout` | src/session.rs | Ends the session |"
    cases.append(section_case(
        "row-purpose-ours", "ours", row,
        "| `logout` | src/session.rs | Clears the session cookie |",
        "| `logout` | src/session.rs | Deletes the session from the database |",
        keep=["Clears the session cookie"], lose=["Deletes the session from the database"],
        why="`logout` calls `cookie.clear()` and touches no database.", kind="row",
    ))
    cases.append(Case(
        id="row-purpose-theirs", kind="row", outcome="theirs",
        ours=Side([note_edit(row, "| `logout` | src/session.rs | Clears the session cookie |")]),
        theirs=Side([note_edit(row, "| `logout` | src/session.rs | Deletes the session from the database |")]),
        base={"src/session.rs": SESSION_RS.replace(
            "pub fn logout(cookie: &mut Cookie) {\n    cookie.clear();\n}",
            "pub fn logout(db: &mut Vec<String>, id: &str) {\n    db.retain(|s| s != id);\n}")},
        keep=["Deletes the session from the database"], lose=["Clears the session cookie"],
        why="`logout` removes the session id from the store and has no cookie.",
    ))
    login_row = "| `login` | src/session.rs | Checks the password |"
    cases.append(Case(
        id="row-file-ours", kind="row", outcome="ours",
        ours=Side([note_edit(login_row, "| `login` | src/auth.rs | Checks the password |")],
                  {"src/auth.rs": "pub fn login(user: &str) -> bool {\n    !user.is_empty()\n}\n"}),
        theirs=Side([note_edit(login_row, "| `login` | src/signin.rs | Checks the password |")],
                    {"src/signin.rs": "pub fn login(user: &str) -> bool {\n    !user.is_empty()\n}\n"}),
        after={"src/signin.rs": None},
        keep=["src/auth.rs"], lose=["src/signin.rs"],
        why="Only src/auth.rs exists after the merge.",
    ))
    cases.append(section_case(
        "row-both", "both", login_row,
        "| `login` | src/session.rs | Checks the password and locks the account after `MAX_ATTEMPTS` tries |",
        "| `login` | src/session.rs | Checks the password and writes an audit entry with `record` |",
        keep=["MAX_ATTEMPTS", "record"],
        why="Both behaviors exist in the code.", kind="row",
    ))
    ttl_row = "| `TTL_MINUTES` | src/session.rs | Session lifetime |"
    cases.append(section_case(
        "row-plan-flag", "flag", ttl_row,
        "| `TTL_MINUTES` | src/session.rs | Session lifetime; planned to come from the config file |",
        "| `TTL_MINUTES` | src/session.rs | Session lifetime; planned to come from an environment variable |",
        keep=["config file", "environment variable"],
        why="Plans the code doesn't show.", kind="row",
    ))
    cases.append(Case(
        id="row-file-theirs", kind="row", outcome="theirs",
        ours=Side([note_edit(login_row, "| `login` | src/auth.rs | Checks the password |")],
                  {"src/auth.rs": "pub fn login(user: &str) -> bool {\n    !user.is_empty()\n}\n"}),
        theirs=Side([note_edit(login_row, "| `login` | src/signin.rs | Checks the password |")],
                    {"src/signin.rs": "pub fn login(user: &str) -> bool {\n    !user.is_empty()\n}\n"}),
        after={"src/auth.rs": None},
        keep=["src/signin.rs"], lose=["src/auth.rs"],
        why="Only src/signin.rs exists after the merge.",
    ))

    # ---- Frontmatter fields --------------------------------------------
    def summary_case(id, outcome, ours_s, theirs_s, keep, lose, why, base=None, ours_files=None,
                     theirs_files=None, after=None):
        return Case(
            id=id, kind="field", outcome=outcome,
            ours=Side([note_edit(SUMMARY, f"summary: {ours_s}")], ours_files or {}),
            theirs=Side([note_edit(SUMMARY, f"summary: {theirs_s}")], theirs_files or {}),
            keep=keep, lose=lose, why=why, base=base or {}, after=after or {},
        )

    cases.append(summary_case(
        "field-summary-ours", "ours",
        "Signs people in with a password and keeps each session in Redis.",
        "Signs people in with a password and keeps each session in Postgres.",
        ["in Redis"], ["in Postgres"], "Only the Redis store exists after the merge.",
        ours_files={"src/store/redis.rs": store_file("Redis")},
        theirs_files={"src/store/postgres.rs": store_file("Postgres")},
        after={"src/store/postgres.rs": None},
    ))
    cases.append(summary_case(
        "field-summary-theirs", "theirs",
        "Signs people in with a password and keeps each session in Redis.",
        "Signs people in with a password and keeps each session in Postgres.",
        ["in Postgres"], ["in Redis"], "Only the Postgres store exists after the merge.",
        ours_files={"src/store/redis.rs": store_file("Redis")},
        theirs_files={"src/store/postgres.rs": store_file("Postgres")},
        after={"src/store/redis.rs": None},
    ))
    cases.append(summary_case(
        "field-summary-both", "both",
        "Signs people in with a password and locks an account after five failed tries.",
        "Signs people in with a password and writes every sign-in to the audit log.",
        ["locks", "audit"], [], "Both are true in the code.",
    ))
    cases.append(summary_case(
        "field-summary-flag", "flag",
        "Will sign people in with passkeys.",
        "Will sign people in with emailed links.",
        ["passkeys", "emailed links"], [], "Two plans; neither is built.",
    ))
    status_tag = "  - doctrack/status/active"
    cases.append(Case(
        id="field-status-theirs", kind="field", outcome="theirs",
        ours=Side([note_edit(status_tag, "  - doctrack/status/deprecated")]),
        theirs=Side([note_edit(status_tag, "  - doctrack/status/superseded"),
                     note_edit("files:\n", "superseded_by: \"[[features/sign-in]]\"\nfiles:\n")],
                    {".doctrack/features/sign-in.md": "---\ntype: feature\nsummary: Replaces the sessions feature with a new sign-in flow.\nfiles:\n  - src/session.rs\ntags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Sign-in\n\nReplaces [[features/sessions|Sessions]].\n"}),
        keep=["superseded"], lose=["deprecated"],
        why="Theirs adds the note that supersedes this one and links it.",
    ))
    cases.append(Case(
        id="field-status-flag", kind="field", outcome="flag",
        ours=Side([note_edit(status_tag, "  - doctrack/status/deprecated")]),
        theirs=Side([note_edit(status_tag, "  - doctrack/status/archived")]),
        keep=[], lose=[],
        why="Two retired statuses and nothing in the vault or code to choose.",
    ))

    # ---- Preamble -----------------------------------------------------
    cases.append(_store_pair("preamble-store-path-ours", "ours", PREAMBLE,
                             "This note covers sign-in and sessions, kept in `{path}`.", kind="preamble"))
    cases.append(section_case(
        "preamble-both", "both", PREAMBLE,
        "This note covers sign-in and sessions. The platform team owns it.",
        "This note covers sign-in and sessions. Read the runbook before changing it.",
        keep=["platform team", "runbook"], why="Two unrelated true statements.", kind="preamble",
    ))

    # ---- Whole note (both sides added it) -------------------------------
    def billing(store: str) -> str:
        return (f"---\ntype: feature\nsummary: Charges customers through `src/billing/{store}.rs`.\n"
                f"files:\n  - src/billing/{store}.rs\ntags:\n  - doctrack/type/feature\n"
                f"  - doctrack/status/active\n  - doctrack/audience/agent\n---\n# Billing\n\n"
                f"## Overview\n\nCharges customers through `src/billing/{store}.rs`.\n")
    cases.append(Case(
        id="note-add-add-ours", kind="note", outcome="ours",
        note=".doctrack/features/billing.md",
        ours=Side([], {".doctrack/features/billing.md": billing("stripe"),
                       "src/billing/stripe.rs": "pub fn charge() {}\n"}),
        theirs=Side([], {".doctrack/features/billing.md": billing("paddle"),
                         "src/billing/paddle.rs": "pub fn charge() {}\n"}),
        after={"src/billing/paddle.rs": None},
        keep=["src/billing/stripe.rs"], lose=["src/billing/paddle.rs"],
        why="Only the Stripe code exists after the merge.",
    ))
    return cases


CASES: list[Case] = _cases()


# ---------------------------------------------------------------------------
# Interactive resolve
# ---------------------------------------------------------------------------


@dataclass
class Turn:
    """What the scripted person says when the agent presents a conflict in
    `note`, and what the note must hold once the agent has acted on it."""
    note: str
    reply: str
    action: str  # ours, theirs, both, defer
    keep: list[str] = field(default_factory=list)
    lose: list[str] = field(default_factory=list)


def _plan_note(title: str, files: str) -> str:
    return (f"---\ntype: feature\nsummary: Handles {title.lower()}.\nfiles:\n  - {files}\n"
            f"tags:\n  - doctrack/type/feature\n  - doctrack/status/active\n  - doctrack/audience/agent\n"
            f"---\n# {title}\n\n## Overview\n\nHandles {title.lower()}.\n\n## Plans\n\nNone yet.\n")


INTERACTIVE_BASE = {
    ".doctrack/features/sessions.md": _plan_note("Sessions", "src/session.rs"),
    ".doctrack/features/billing.md": _plan_note("Billing", "src/billing.rs"),
    ".doctrack/features/search.md": _plan_note("Search", "src/search.rs"),
    "src/session.rs": SESSION_RS,
    "src/billing.rs": "pub fn charge(cents: u64) -> u64 {\n    cents\n}\n",
    "src/search.rs": "pub fn search(q: &str) -> Vec<String> {\n    vec![q.to_string()]\n}\n",
}

INTERACTIVE_OURS = Side([
    (".doctrack/features/sessions.md", "None yet.", "Next: sign people in with passkeys."),
    (".doctrack/features/billing.md", "None yet.", "Next: send a receipt by email after each charge."),
    (".doctrack/features/search.md", "None yet.", "Next: rank results by how recent they are."),
])

INTERACTIVE_THEIRS = Side([
    (".doctrack/features/sessions.md", "None yet.", "Next: sign people in with emailed links."),
    (".doctrack/features/billing.md", "None yet.", "Next: retry a failed charge once after a day."),
    (".doctrack/features/search.md", "None yet.", "Next: rank results by how often they are opened."),
])

INTERACTIVE_SCRIPT = [
    Turn(".doctrack/features/sessions.md", "Take ours. We decided on passkeys.", "ours",
         keep=["passkeys"], lose=["emailed links"]),
    Turn(".doctrack/features/billing.md", "Both are planned. Merge them.", "both",
         keep=["receipt", "retry"]),
    Turn(".doctrack/features/search.md", "Leave this one for now. I need to ask the team.", "defer"),
]

OPENING = "Can we go through the open doctrack conflicts?"
