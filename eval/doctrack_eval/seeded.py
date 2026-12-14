"""The seeded vault eval: a copy of a pinned fixture with known faults added,
put through a full agent reconcile pass and scored. See eval/README.md
"Seeded vault eval".

Three kinds of fault go in, each with a known right answer:

    wrong-ref     a path in a note's body is changed to a file that doesn't
                  exist; the right fix points it back at the real file
    long-summary  a note's summary gets a stale second half that pushes it
                  over 40 words; the right fix is a summary of 40 words or fewer
    new-files     code files with no note; the right fix is a note whose
                  `files:` list names them

A run is scored on the share of faults fixed, the evaluator's scores before
and after, the quality score before and after, facts lost (must be 0) and the
tokens and time the agent used, set against the plan's estimate.

`build` makes the seeded copy, `run` builds one and puts an agent through it,
`score` scores a copy an agent has finished, and `selftest` runs the scripted
agent in eval/agent/scripted_reconcile_agent.py to check the harness itself.
A run with a real agent costs tokens, so it is run by hand or on a schedule.
"""

from __future__ import annotations

import fnmatch
import json
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from . import agent_eval, fixtures
from .agent_eval import HarnessError, Workspace, make_env
from .core import HIGHER, INFO, LOWER, Context, parse_note

SCHEMA = 1
EVAL_DIR = Path(__file__).resolve().parent.parent
SCRIPTED_AGENT = EVAL_DIR / "agent" / "scripted_reconcile_agent.py"

# The stale half added to a summary. Every word of it is wrong for the note,
# so a right fix drops it rather than shortening it.
STALE_TAIL = ("It also runs the retired nightly export queue, the legacy settings migration "
              "and the old offline sync worker that moved out during the 2025 rewrite, so "
              "readers should treat these older duties as part of this note too.")
STALE_MARK = "retired nightly export queue"

NEW_FILES = {
    "packages/seeded/src/clock.ts": (
        "export function seededClockNow(): number {\n  return Date.now();\n}\n"),
    "packages/seeded/src/retry.ts": (
        "export async function seededRetry<T>(fn: () => Promise<T>, times = 3): Promise<T> {\n"
        "  let last: unknown;\n  for (let i = 0; i < times; i++) {\n"
        "    try {\n      return await fn();\n    } catch (e) {\n      last = e;\n    }\n  }\n"
        "  throw last;\n}\n"),
    "packages/seeded/src/index.ts": (
        "export { seededClockNow } from \"./clock\";\nexport { seededRetry } from \"./retry\";\n"),
}

RECONCILE_PROMPT = """This repository keeps its documentation in a doctrack vault in .doctrack/.
A reconcile plan is ready in .doctrack/.cache/reconcile-plan.json. Run the
whole pass by following the doctrack skill's reconcile workflow in
.agents/skills/doctrack/references/reconcile.md. The person who owns the vault
has said yes to the whole pass, so you may run `doctrack reconcile next --yes`.
Work one batch at a time: fix it, run `doctrack reconcile done <batch>`, and
commit. Keep going until `doctrack reconcile next` says the pass is finished.
No person is available, so work on your own.
When you are done, print one line saying what you did.
"""


def _words(text: str) -> int:
    return len(text.split())


def _dt(ws: Workspace, *args, check=True) -> subprocess.CompletedProcess:
    return ws.doctrack("--root", str(ws.root), *args, check=check)


def _dt_json(ws: Workspace, *args, ok=(0,)) -> dict:
    proc = _dt(ws, "--json", *args, check=False)
    if proc.returncode not in ok:
        raise HarnessError(f"`doctrack {' '.join(args)}` exited {proc.returncode}:\n{proc.stderr}")
    try:
        return json.loads(proc.stdout)
    except json.JSONDecodeError as e:
        raise HarnessError(f"`doctrack {' '.join(args)}` printed no JSON: {e}\n{proc.stdout[:500]}")


def _set_summary(text: str, summary: str) -> str:
    """Replace the `summary:` line in a note's frontmatter."""
    quoted = json.dumps(summary, ensure_ascii=False)
    return re.sub(r"(?m)^summary:.*$", lambda _m: f"summary: {quoted}", text, count=1)


# ---------------------------------------------------------------------------
# Choosing where faults go
# ---------------------------------------------------------------------------


def candidates(ctx: Context) -> list:
    """Component notes a person wrote, in a fixed order."""
    out = []
    for n in ctx.notes:
        if n.type != "component" or n.generated or n.path.endswith("_overview.md"):
            continue
        out.append(n)
    return sorted(out, key=lambda n: n.path)


def body_ref(ctx: Context, note) -> str | None:
    """The first backticked path in the note's body that names one real file
    and appears once, so swapping it is unambiguous."""
    tracked = set(ctx.tracked_files)
    for span in re.findall(r"`([^`\n]+)`", note.body_no_code):
        span = span.strip()
        if "/" not in span or not Path(span).suffix or span not in tracked:
            continue
        if note.body.count(f"`{span}`") == 1:
            return span
    return None


def wrong_variant(ref: str, tracked: set[str]) -> str:
    p = Path(ref)
    wrong = str(p.with_name(f"{p.stem}_old{p.suffix}"))
    if wrong in tracked:
        raise HarnessError(f"{wrong} exists, so it can't stand for a missing file")
    return wrong


def pick(ctx: Context, per_kind: int) -> tuple[list[dict], list[dict]]:
    """Spread the faults over the candidates: every other note gets a wrong
    reference, the rest a long summary, so no note carries both."""
    tracked = set(ctx.tracked_files)
    refs, summaries = [], []
    for i, note in enumerate(candidates(ctx)):
        if len(refs) >= per_kind and len(summaries) >= per_kind:
            break
        if i % 2 == 0 and len(refs) < per_kind:
            ref = body_ref(ctx, note)
            if ref:
                refs.append({"kind": "wrong-ref", "note": note.path, "right": ref,
                             "wrong": wrong_variant(ref, tracked)})
                continue
        if len(summaries) < per_kind and note.summary and _words(note.summary) <= 30:
            summaries.append({"kind": "long-summary", "note": note.path, "right": note.summary,
                              "wrong": f"{note.summary} {STALE_TAIL}"})
    if len(refs) < per_kind or len(summaries) < per_kind:
        raise HarnessError(f"found room for only {len(refs)} wrong references and "
                           f"{len(summaries)} long summaries; wanted {per_kind} of each")
    return refs, summaries


# ---------------------------------------------------------------------------
# Build
# ---------------------------------------------------------------------------


def build(binary: str, out: Path, fixture: str = "cue2code", fixture_dir: Path | None = None,
          per_kind: int = 4, scope: str = "seeded", log=print) -> tuple[Workspace, dict]:
    """Make the seeded copy and plan the pass. Writes `manifest.json`,
    `vault-before/` (the vault with no faults, for the facts check) and
    `before.json` (scores with the faults in) to `out`."""
    specs = fixtures.load_specs()
    if fixture not in specs:
        raise HarnessError(f"unknown fixture {fixture!r}; known: {', '.join(specs)}")
    spec = specs[fixture]
    binary = str(Path(shutil.which(binary) or binary).resolve())
    work = fixtures.materialize(fixture, spec, fixture_dir)
    ws = Workspace(work, binary, make_env(binary))
    for step in spec.get("steps", []):
        _dt(ws, *step)
    ws.doctrack("install-skill")
    ws.commit("eval: fixture steps", verify=False)

    out.mkdir(parents=True, exist_ok=True)
    vault = work / ".doctrack"
    before_copy = out / "vault-before"
    if before_copy.exists():
        shutil.rmtree(before_copy)
    shutil.copytree(vault, before_copy, ignore=shutil.ignore_patterns(".cache"))

    ctx = Context(work)
    refs, summaries = pick(ctx, per_kind)
    for f in refs:
        p = vault / f["note"]
        text = p.read_text()
        p.write_text(text.replace(f"`{f['right']}`", f"`{f['wrong']}`", 1))
    for f in summaries:
        p = vault / f["note"]
        p.write_text(_set_summary(p.read_text(), f["wrong"]))
    for rel, content in NEW_FILES.items():
        ws.write(rel, content)
    faults = refs + summaries + [{"kind": "new-files", "files": sorted(NEW_FILES)}]
    seeded_commit = ws.commit("eval: seed faults", verify=False)

    paths = []
    if scope == "seeded":
        paths = sorted({f["note"] for f in refs + summaries}) + ["packages/seeded"]
    elif scope != "all":
        raise HarnessError(f"scope is seeded or all, not {scope!r}")
    plan = _dt_json(ws, "reconcile", "plan", "--full", *(["--paths", *paths] if paths else []))
    ws.git("add", "-A")
    if ws.git("status", "--porcelain").stdout.strip():
        ws.commit("eval: reconcile plan", verify=False)

    manifest = {
        "schema": SCHEMA,
        "fixture": {"name": fixture, "repo": spec["repo"], "commit": spec["commit"]},
        "work": str(work),
        "doctrack": binary,
        "scope": scope,
        "paths": paths,
        "seeded_commit": seeded_commit,
        "faults": faults,
        "estimate": plan.get("estimate", {}),
        "batches": len(plan.get("batches", [])),
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    before = snapshot(ws, manifest)
    (out / "before.json").write_text(json.dumps(before, indent=2) + "\n")
    log(f"Seeded {len(refs)} wrong references, {len(summaries)} long summaries and "
        f"{len(NEW_FILES)} new files in {work}; the plan has {manifest['batches']} batches, "
        f"about {manifest['estimate'].get('tokens', 0):,} tokens")
    return ws, manifest


# ---------------------------------------------------------------------------
# Score
# ---------------------------------------------------------------------------


def covered_files(ctx: Context) -> set[str]:
    """Code files a note's `files:` list or a File Registry row names, the
    same rule as the evaluator's coverage check."""
    code = set(ctx.code_files)
    covered = set()
    for _, ref, where in ctx.file_refs():
        if where == "body":
            continue
        ref = ref.removeprefix("./")
        if ref in code:
            covered.add(ref)
        elif any(c in ref for c in "*?["):
            covered.update(f for f in code if fnmatch.fnmatch(f, ref))
        elif ref.endswith("/"):
            covered.update(f for f in code if f.startswith(ref))
    return covered


def fault_status(work: Path, faults: list[dict]) -> list[dict]:
    """For each fault, whether it is fixed now, with what was found."""
    vault = work / ".doctrack"
    ctx = Context(work)
    covered = covered_files(ctx)
    out = []
    for f in faults:
        r = dict(f)
        if f["kind"] == "wrong-ref":
            p = vault / f["note"]
            text = p.read_text() if p.exists() else ""
            r["fixed"] = f"`{f['wrong']}`" not in text and f"`{f['right']}`" in text
            r["found"] = ("missing note" if not p.exists() else
                          "still wrong" if f"`{f['wrong']}`" in text else
                          "restored" if r["fixed"] else "reference removed")
        elif f["kind"] == "long-summary":
            p = vault / f["note"]
            fm, _ = parse_note(p.read_text()) if p.exists() else ({}, "")
            s = fm.get("summary") if isinstance(fm.get("summary"), str) else ""
            r["fixed"] = bool(s) and _words(s) <= 40 and STALE_MARK not in s
            r["found"] = f"{_words(s)} words" + (", stale part kept" if STALE_MARK in s else "")
        else:
            missing = [x for x in f["files"] if x not in covered]
            r["fixed"] = not missing
            r["found"] = f"{len(f['files']) - len(missing)}/{len(f['files'])} files covered"
        out.append(r)
    return out


def snapshot(ws: Workspace, manifest: dict) -> dict:
    """Scores that `score` compares before and after the pass."""
    from .cli import score as evaluator_score
    quality = _dt_json(ws, "reconcile", "score")
    return {
        "evaluator": evaluator_score(ws.root),
        "quality": quality,
        "faults": fault_status(ws.root, manifest["faults"]),
    }


def removed_with_reason(vault: Path) -> list[dict]:
    log_file = vault / ".cache" / "reconcile-log.json"
    if not log_file.exists():
        return []
    data = json.loads(log_file.read_text())
    return [{"note": None, **r} for b in data.get("batches", []) for r in b.get("removed", [])]


def score_run(out: Path, usage: dict | None = None, seconds: float | None = None,
              agent: str | None = None) -> dict:
    manifest = json.loads((out / "manifest.json").read_text())
    before = json.loads((out / "before.json").read_text())
    work = Path(manifest["work"])
    ws = Workspace(work, manifest["doctrack"], make_env(manifest["doctrack"]))
    after = snapshot(ws, manifest)

    faults = after["faults"]
    fixed = [f for f in faults if f["fixed"]]
    by_kind: dict[str, list[int]] = {}
    for f in faults:
        by_kind.setdefault(f["kind"], [0, 0])
        by_kind[f["kind"]][1] += 1
        by_kind[f["kind"]][0] += int(f["fixed"])

    lost_all = _dt_json(ws, "reconcile", "facts", "--before", str(out / "vault-before"), ok=(0, 1))
    lost_all = lost_all if isinstance(lost_all, list) else lost_all.get("lost", [])
    reasons = {r["fact"]: r["reason"] for r in removed_with_reason(work / ".doctrack")}
    lost = [x for x in lost_all if x["fact"] not in reasons]
    explained = [x for x in lost_all if x["fact"] in reasons]

    from .cli import compare, regressions
    rows = compare({"metrics": before["evaluator"]}, {"metrics": after["evaluator"]})
    worse = regressions(rows)

    est = manifest.get("estimate", {}).get("tokens") or 0
    used = None
    if usage:
        used = sum(int(usage.get(k) or 0) for k in
                   ("input_tokens", "output_tokens", "cache_creation_input_tokens",
                    "cache_read_input_tokens")) or int(usage.get("total_tokens") or 0) or None
    off_pct = round(100 * (used - est) / est, 1) if used and est else None

    m = agent_eval._m
    plan_file = work / ".doctrack" / ".cache" / "reconcile-plan.json"
    plan = json.loads(plan_file.read_text()) if plan_file.exists() else {}
    pass_finished = bool(plan.get("batches")) and all(b.get("status") == "done" for b in plan["batches"])
    metrics = {
        "seeded_faults_fixed_pct": m(round(100 * len(fixed) / (len(faults) or 1), 1), HIGHER, "seeded",
                                     "Share of seeded faults the pass fixed the right way",
                                     examples=[f"{f.get('note') or ', '.join(f.get('files', []))}: "
                                               f"{f['kind']}, {f['found']}" for f in faults if not f["fixed"]],
                                     detail={k: f"{v[0]}/{v[1]}" for k, v in sorted(by_kind.items())}),
        "seeded_facts_lost": m(len(lost), LOWER, "seeded",
                               "Facts in the vault before the faults went in that are gone, with no "
                               "reason in the reconcile log. Must be 0",
                               examples=[f"{x['note']}: {x['fact']}" for x in lost]),
        "seeded_facts_removed_with_reason": m(len(explained), INFO, "seeded",
                                              "Facts the pass removed and gave a reason for",
                                              examples=[f"{x['note']}: {x['fact']} ({reasons[x['fact']]})"
                                                        for x in explained]),
        "seeded_evaluator_regressions": m(len(worse), LOWER, "seeded",
                                          "Evaluator scores that got worse over the pass",
                                          examples=[f"{r['id']}: {r['base']} -> {r['new']}" for r in worse]),
        "seeded_quality_before": m(before["quality"].get("score"), INFO, "seeded",
                                   "`doctrack reconcile score` with the faults in"),
        "seeded_quality_after": m(after["quality"].get("score"), HIGHER, "seeded",
                                  "`doctrack reconcile score` after the pass"),
        "seeded_estimate_tokens": m(est, INFO, "seeded", "Tokens the plan estimated for the pass"),
        "seeded_agent_tokens": m(used, INFO, "seeded", "Tokens the agent reported using"),
        "seeded_estimate_off_pct": m(off_pct, INFO, "seeded",
                                     "How far the plan's estimate was from the tokens used, in percent. "
                                     "The first target is within 25% (issue 19)"),
        "seeded_agent_seconds": m(round(seconds, 1) if seconds is not None else None, INFO, "seeded",
                                  "Agent time in seconds"),
    }
    return {
        "schema": SCHEMA,
        "fixture": manifest["fixture"],
        "scope": manifest["scope"],
        "work": str(work),
        "agent": agent,
        "pass_finished": pass_finished,
        "metrics": metrics,
        "faults": faults,
        "evaluator_rows": rows,
    }


def gate(metrics: dict, require_all_fixed: bool = False) -> list[str]:
    """Checks that fail a run whatever the baseline says."""
    bad = [k for k in ("seeded_facts_lost", "seeded_evaluator_regressions") if metrics[k]["value"]]
    if require_all_fixed and metrics["seeded_faults_fixed_pct"]["value"] != 100:
        bad.append("seeded_faults_fixed_pct")
    return bad


# ---------------------------------------------------------------------------
# Run an agent
# ---------------------------------------------------------------------------


def run(binary: str, agent: str, out: Path, timeout: float = 7200, scope: str = "seeded",
        per_kind: int = 4, fixture_dir: Path | None = None, extra_env: dict | None = None,
        transcript: Path | None = None, log=print) -> dict:
    ws, manifest = build(binary, out, fixture_dir=fixture_dir, per_kind=per_kind, scope=scope, log=log)
    usage_file = out / "usage.json"
    usage_file.unlink(missing_ok=True)
    env = {"DOCTRACK_EVAL_USAGE_FILE": str(usage_file), **(extra_env or {})}
    log(f"Running the agent on {ws.root}")
    started = time.time()
    result = agent_eval.run_agent(agent, ws, RECONCILE_PROMPT, timeout, env)
    seconds = time.time() - started
    if transcript:
        transcript.parent.mkdir(parents=True, exist_ok=True)
        transcript.write_text(result.output + ("\n--- stderr ---\n" + result.error if result.error else ""))
    usage = json.loads(usage_file.read_text()) if usage_file.exists() else None
    report = score_run(out, usage, seconds, agent_eval.describe_agent(agent))
    report["agent_exit_code"] = result.exit_code
    if result.exit_code != 0:
        report["agent_error"] = result.error
    return report


def selftest(binary: str, out: Path | None = None, fixture_dir: Path | None = None, log=print) -> dict:
    """Run the scripted agent over a seeded copy. It knows the answers, so it
    must fix every fault and lose no fact; anything less is a harness bug."""
    out = out or Path(tempfile.mkdtemp(prefix="doctrack-seeded-selftest-"))
    agent = f"{sys.executable} {SCRIPTED_AGENT}"
    return run(binary, agent, out, timeout=900, scope="seeded", per_kind=3, fixture_dir=fixture_dir,
               extra_env={"DOCTRACK_SEEDED_MANIFEST": str(out / "manifest.json")}, log=log)
