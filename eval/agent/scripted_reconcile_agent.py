#!/usr/bin/env python3
"""A scripted stand-in for a real agent on the seeded vault eval, used to test
the harness without spending tokens. It is not an eval of anything.

It reads the answers from the manifest that DOCTRACK_SEEDED_MANIFEST names,
which the harness only sets for `run.py seeded selftest`. A real agent never
sees it. It works the way the skill's reconcile workflow says: one batch at a
time with `doctrack reconcile next` and `done`, and one commit per batch.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

DOCTRACK = os.environ.get("DOCTRACK_BIN", "doctrack")
ROOT = Path(os.environ.get("DOCTRACK_ROOT", ".")).resolve()
VAULT = ROOT / ".doctrack"
FEATURE = "platform-runtime-and-blob-seams"
NEW_NOTE = f"components/{FEATURE}/seeded-utilities.md"
PLACEHOLDER = "TODO(doctrack)"


def dt(*args) -> tuple[int, dict]:
    proc = subprocess.run([DOCTRACK, "--json", "--root", str(ROOT), *args], capture_output=True, text=True)
    try:
        return proc.returncode, json.loads(proc.stdout)
    except json.JSONDecodeError:
        sys.exit(f"doctrack {' '.join(args)} exited {proc.returncode}: {proc.stderr}")


def git(*args):
    subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True)


def set_summary(text: str, summary: str) -> str:
    quoted = json.dumps(summary, ensure_ascii=False)
    return re.sub(r"(?m)^summary:.*$", lambda _m: f"summary: {quoted}", text, count=1)


def fix_note(rel: str, faults: list[dict]):
    p = VAULT / rel
    text = p.read_text()
    for f in faults:
        if f.get("note") != rel:
            continue
        if f["kind"] == "wrong-ref":
            text = text.replace(f"`{f['wrong']}`", f"`{f['right']}`")
        elif f["kind"] == "long-summary":
            text = set_summary(text, f["right"])
    p.write_text(text)


def fill_placeholders(rel: str):
    """Write a short At a glance box where doctrack left a placeholder."""
    p = VAULT / rel
    text = p.read_text()
    if PLACEHOLDER not in text:
        return
    title = next((l[2:].strip() for l in text.splitlines() if l.startswith("# ")), Path(rel).stem)
    text = re.sub(rf"{re.escape(PLACEHOLDER)}:[^\n]*?(?= Part of |$)", f"This note covers {title}.",
                  text, flags=re.MULTILINE)
    p.write_text(text)


def write_new_note(files: list[str]):
    summary = "Small shared helpers for the seeded package: a clock and a retry wrapper."
    lines = [
        "---",
        f'feature: "[[features/{FEATURE}]]"',
        "type: component",
        "files:",
        *[f"  - {f}" for f in files],
        "status: active",
        "tags:",
        "  - doctrack/type/component",
        "  - doctrack/status/active",
        "aliases:",
        '  - "Seeded Utilities"',
        f'summary: "{summary}"',
        "---",
        "",
        "# Seeded Utilities",
        "",
        "> [!abstract] At a glance",
        f"> {summary} Part of [[features/{FEATURE}|Platform Runtime and Blob Seams]].",
        "",
        "## Responsibility",
        "",
        *[f"- `{f}`: exported from the package entry point." for f in files],
        "",
    ]
    p = VAULT / NEW_NOTE
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text("\n".join(lines))
    project = VAULT / "_project.md"
    text = project.read_text()
    rows = "".join(f"| {f} | {FEATURE} | seeded-utilities |\n" for f in files)
    m = re.search(r"## File Registry\n(?:.*\n)*?\|[- |]+\|\n", text)
    if m:
        text = text[:m.end()] + rows + text[m.end():]
        project.write_text(text)


def main() -> int:
    manifest = json.loads(Path(os.environ["DOCTRACK_SEEDED_MANIFEST"]).read_text())
    faults = manifest["faults"]
    done = 0
    for _ in range(200):
        code, handout = dt("reconcile", "next", "--yes")
        if handout.get("status") == "finished":
            break
        if handout.get("status") != "batch":
            print(f"unexpected handout: {handout}", file=sys.stderr)
            return 1
        batch = handout["batch"]["id"]
        for n in handout["notes"]:
            fix_note(n["path"], faults)
            fill_placeholders(n["path"])
        if handout.get("new_files"):
            write_new_note(sorted(handout["new_files"]))
        code, report = dt("reconcile", "done", batch)
        if not report.get("ok"):
            # Findings the faults didn't add stay for a real agent: only the
            # seeded faults are this script's to fix.
            if report.get("errors") or report.get("lost") or report.get("placeholders") \
                    or report.get("undocumented"):
                print(f"done {batch} refused: {json.dumps(report)}", file=sys.stderr)
                return 1
            code, report = dt("reconcile", "done", batch, "--allow-findings")
            if not report.get("ok"):
                print(f"done {batch} refused: {json.dumps(report)}", file=sys.stderr)
                return 1
        git("add", "-A")
        git("commit", "-q", "--no-verify", "-m", f"docs: reconcile {batch}")
        done += 1
    usage_file = os.environ.get("DOCTRACK_EVAL_USAGE_FILE")
    if usage_file:
        Path(usage_file).write_text(json.dumps({"input_tokens": 0, "output_tokens": 0}) + "\n")
    print(f"Reconciled {done} batches.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
