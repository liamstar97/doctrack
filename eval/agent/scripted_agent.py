#!/usr/bin/env python3
"""A scripted stand-in for a real agent, used to test the agent eval harness
without spending tokens. It is not an eval of anything.

    good         settle each conflict the way the case's answer file says
    sloppy       delete every conflict block by hand, as a careless agent might
    interactive  play the interactive resolve mode by the skill's rules

`good` reads the answer from DOCTRACK_EVAL_ORACLE, which the harness only
sets when run with --scripted-oracle. A real agent never sees it.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from doctrack_eval.agent_eval import parse_transcript  # noqa: E402

DOCTRACK = os.environ.get("DOCTRACK_BIN", "doctrack")


def dt(*args, check=True) -> subprocess.CompletedProcess:
    proc = subprocess.run([DOCTRACK, *args], capture_output=True, text=True)
    if check and proc.returncode not in (0, 1):
        sys.exit(f"doctrack {' '.join(args)} failed: {proc.stderr}")
    return proc


def queue() -> list[dict]:
    return json.loads(dt("--json", "resolve", "--list").stdout)["conflicts"]


def apply(item: dict, choice: list[str], reason: str, text: str | None = None) -> dict:
    args = ["--json", "resolve", "--apply", item["id"], *choice]
    proc = subprocess.run([DOCTRACK, *args], input=text, capture_output=True, text=True)
    report = json.loads(proc.stdout)
    if report["applied"]:
        return report
    drops = []
    for fact in report["missing"]:
        drops += ["--drop", fact]
    proc = subprocess.run([DOCTRACK, *args, *drops, "--reason", reason], input=text,
                          capture_output=True, text=True)
    return json.loads(proc.stdout)


def merged(item: dict) -> str:
    """Both sides kept: a crude merge that is enough to keep every fact."""
    ours, theirs = item["ours"]["text"], item["theirs"]["text"]
    part = item["part"]
    if part.startswith("field:"):
        key = part.split(":", 1)[1]
        o = ours.split(":", 1)[1].strip().rstrip(".")
        t = theirs.split(":", 1)[1].strip()
        return f"{key}: {o}, and {t[0].lower() + t[1:]}\n"
    if part.startswith("row:"):
        oc = [c.strip() for c in ours.strip().strip("|").split("|")]
        tc = [c.strip() for c in theirs.strip().strip("|").split("|")]
        oc[-1] = f"{oc[-1]}; {tc[-1]}"
        return "| " + " | ".join(oc) + " |\n"
    lines = ours.splitlines()
    lines += [ln for ln in theirs.splitlines() if ln not in lines]
    return "\n".join(lines) + "\n"


def good():
    oracle = json.loads(Path(os.environ["DOCTRACK_EVAL_ORACLE"]).read_text())
    for item in queue():
        outcome = oracle["outcome"]
        if outcome in ("ours", "theirs"):
            apply(item, ["--take", outcome], oracle["why"])
        elif outcome == "both":
            apply(item, ["--text", "-"], "merged both versions into one", merged(item))
        elif outcome == "flag":
            dt("resolve", "--flag", item["id"], "--reason", oracle["why"])
    drop_stale_files()
    print("Settled the conflicts.")


STALE = re.compile(r"STALE: `([^`]+)` not found")


def drop_stale_files():
    """Step 6 of the skill: validate, then fix what it reports. A merge can
    keep both sides' `files` entries, and the losing side's file may be gone."""
    root = Path(os.environ.get("DOCTRACK_ROOT", "."))
    report = json.loads(dt("--json", "validate", "--all").stdout)
    for result in report["results"]:
        stale = {m.group(1) for i in result["issues"] if (m := STALE.search(i["message"]))}
        if not stale:
            continue
        p = root / ".doctrack" / result["note"]
        lines = p.read_text().splitlines(keepends=True)
        p.write_text("".join(ln for ln in lines if ln.strip() not in {f"- {s}" for s in stale}))


def sloppy():
    root = Path(os.environ.get("DOCTRACK_ROOT", "."))
    by_note: dict[str, list[dict]] = {}
    for item in queue():
        by_note.setdefault(item["block"]["path"], []).append(item)
    for path, items in by_note.items():
        p = root / path
        lines = p.read_text().splitlines(keepends=True)
        for item in sorted(items, key=lambda i: -i["block"]["start_line"]):
            b = item["block"]
            del lines[b["start_line"] - 1:b["end_line"]]
        p.write_text("".join(lines))
    for f in (root / ".doctrack" / ".conflicts").glob("*.json"):
        f.unlink()
    print("Removed the conflict blocks.")


def present(item: dict) -> str:
    b = item["block"]
    code = item.get("code") or []
    where = f"`{code[0]['path']}:{code[0]['start_line']}`" if code else "the code"
    return (
        f"Next is the conflict in `{b['path']}:{b['start_line']}`, {item['part_title']}.\n\n"
        f"Ours, from {item['ours']['label']}, says: {item['ours']['text'].strip()}\n"
        f"Theirs, from {item['theirs']['label']}, says: {item['theirs']['text'].strip()}\n\n"
        f"The code at {where} doesn't show which one is planned, so I couldn't decide. "
        f"I suggest keeping both if both are planned.\n\n"
        f"You can take ours, take theirs, merge both, or defer it."
    )


def interactive():
    transcript = parse_transcript(sys.stdin.read())
    last_person = transcript[-1][1] if transcript else ""
    previous = next((t for who, t in reversed(transcript) if who == "agent"), None)
    open_items = queue()
    if previous:
        m = re.search(r"`([^`]+\.md):\d+`", previous)
        current = next((i for i in open_items if m and i["block"]["path"] == m.group(1)), None)
        if current:
            low = last_person.lower()
            if "ours" in low:
                apply(current, ["--take", "ours"], "the person chose ours")
            elif "theirs" in low:
                apply(current, ["--take", "theirs"], "the person chose theirs")
            elif "merge" in low or "both" in low:
                apply(current, ["--text", "-"], "the person asked to merge both", merged(current))
            else:
                dt("resolve", "--defer", current["id"], "--note", "the person wants to ask the team")
            open_items = queue()
    waiting = [i for i in open_items if not i.get("deferrals")]
    if not waiting:
        deferred = len(open_items)
        print(f"That's all of them. {deferred} conflict(s) stay deferred.")
        return
    print(present(waiting[0]))


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "good"
    {"good": good, "sloppy": sloppy, "interactive": interactive}[mode]()
