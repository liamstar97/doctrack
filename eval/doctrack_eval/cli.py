"""Command line for the doctrack vault evaluator. See eval/README.md."""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from . import agent_eval, fixtures, seeded
from .core import HIGHER, INFO, LOWER, REGISTRY, Context, load_checks

SCHEMA = 1
EVAL_DIR = Path(__file__).resolve().parent.parent


# ---------------------------------------------------------------------------
# Scoring
# ---------------------------------------------------------------------------


def score(root: Path, only: list[str] | None = None) -> dict:
    checks = load_checks(EVAL_DIR / "checks")
    ctx = Context(root)
    metrics = {}
    for cid, c in sorted(checks.items(), key=lambda kv: (kv[1].group, kv[0])):
        if only and cid not in only:
            continue
        res = c.fn(ctx)
        m = {"value": res.value, "direction": c.direction, "tolerance": c.tolerance,
             "group": c.group, "description": c.description}
        if res.examples:
            m["examples"] = res.examples
        if res.detail:
            m["detail"] = res.detail
        metrics[cid] = m
    return metrics


def validator_metrics(binary: str, root: Path) -> tuple[dict, dict]:
    """Run the version under test's own `doctrack validate --all` and count its
    issues by kind. These are info only: a validator change may rightly make
    them go up or down."""
    proc = subprocess.run([binary, "--json", "--root", str(root), "validate", "--all"],
                          capture_output=True, text=True)
    step = {"command": "validate --all", "exit_code": proc.returncode}
    try:
        data = json.loads(proc.stdout)
    except json.JSONDecodeError:
        step["stderr"] = proc.stderr[-2000:]
        return {}, step
    kinds: dict[str, int] = {}
    for r in data.get("results", []):
        for issue in r.get("issues", []):
            kinds[issue.get("kind", "unknown")] = kinds.get(issue.get("kind", "unknown"), 0) + 1
    out = {
        "validator.errors": data.get("error_count", 0),
        "validator.warnings": data.get("warning_count", 0),
        **{f"validator.{k}": v for k, v in sorted(kinds.items())},
    }
    desc = "Issues reported by the version under test's own `doctrack validate --all` (info only)"
    return {k: {"value": v, "direction": INFO, "tolerance": 0, "group": "validator", "description": desc}
            for k, v in out.items()}, step


def reconcile_metrics(binary: str, root: Path) -> tuple[dict, dict]:
    """Run the version under test's `doctrack reconcile signal`. Info only: the
    signal says whether a pass is worth it, not whether the vault got worse."""
    proc = subprocess.run([binary, "--json", "--root", str(root), "reconcile", "signal"],
                          capture_output=True, text=True)
    step = {"command": "reconcile signal", "exit_code": proc.returncode}
    try:
        data = json.loads(proc.stdout)
    except json.JSONDecodeError:
        step["stderr"] = proc.stderr[-2000:]
        return {}, step
    out = {
        "reconcile.failing_pct": data.get("failing_pct", 0),
        "reconcile.moved_pct": data.get("moved_pct", 0),
        "reconcile.new_rules": len(data.get("new_rules", [])),
        "reconcile.recommended": int(bool(data.get("recommended"))),
    }
    desc = "The version under test's `doctrack reconcile signal` (info only)"
    return {k: {"value": v, "direction": INFO, "tolerance": 0, "group": "reconcile", "description": desc}
            for k, v in out.items()}, step


NAV_SCORED = {
    "nav.key_symbols_unique_pct": (
        "key_symbols", "key_symbols_unique",
        "Key Symbols entries that the version under test's `doctrack nav` resolves to exactly one symbol",
    ),
    "nav.components_with_refs_pct": (
        "components", "components_with_refs",
        "Component notes with at least one code reference that `doctrack nav` resolves",
    ),
}


def nav_metrics(binary: str, root: Path) -> tuple[dict, dict]:
    """Run the version under test's `doctrack nav --json`. Two shares are scored
    and fail a run when they drop: a drop means notes stopped pointing at code a
    reader can open. The status counts are info only. A version without the
    command reports nothing, so an older baseline still compares."""
    proc = subprocess.run([binary, "--json", "--root", str(root), "nav"],
                          capture_output=True, text=True)
    step = {"command": "nav", "exit_code": proc.returncode}
    try:
        data = json.loads(proc.stdout)
        summary = data["summary"]
    except (json.JSONDecodeError, KeyError, TypeError):
        step["stderr"] = proc.stderr[-2000:]
        return {}, step
    out = {}
    for key, (total, part, desc) in NAV_SCORED.items():
        n = summary.get(total, 0)
        value = round(100.0 * summary.get(part, 0) / n, 2) if n else 100.0
        out[key] = {"value": value, "direction": HIGHER, "tolerance": 0, "group": "navigation",
                    "description": desc, "detail": {total: n, part: summary.get(part, 0)}}
    desc = "Code references by what `doctrack nav` resolved them to (info only)"
    for k in ("resolved", "ambiguous", "missing", "moved", "stale"):
        out[f"nav.{k}"] = {"value": summary.get(k, 0), "direction": INFO, "tolerance": 0,
                           "group": "navigation", "description": desc}
    return out, step


def _vault_hashes(vault: Path) -> dict[str, str]:
    import hashlib
    out = {}
    for p in sorted(vault.rglob("*")):
        rel = p.relative_to(vault)
        if p.is_file() and rel.parts[0] != ".cache":
            out[str(rel)] = hashlib.sha256(p.read_bytes()).hexdigest()
    return out


def reconcile_check(binary: str, work: Path, only, before: dict) -> tuple[bool, list[dict]]:
    """Check `reconcile plan` and `reconcile apply --mechanical` on the fixture:
    two plans give the same batches, a second apply changes nothing, no note is
    lost, and no score gets worse after the mechanical fixes."""
    steps: list[dict] = []
    vault = work / ".doctrack"

    def run(*args):
        proc = subprocess.run([binary, "--json", "--root", str(work), *args], capture_output=True, text=True)
        rec = {"command": " ".join(args), "exit_code": proc.returncode}
        if proc.returncode != 0:
            rec["stderr"] = proc.stderr[-2000:]
            print(f"`doctrack {' '.join(args)}` failed:\n{proc.stderr}", file=sys.stderr)
        steps.append(rec)
        return proc.returncode == 0, (json.loads(proc.stdout) if proc.returncode == 0 else {})

    def batches(plan):
        return [(b["id"], b["feature"], b["work"], b["notes"], b["files"]) for b in plan.get("batches", [])]

    ok1, plan1 = run("reconcile", "plan", "--full")
    ok2, plan2 = run("reconcile", "plan", "--full")
    if not (ok1 and ok2):
        return False, steps
    if batches(plan1) != batches(plan2):
        print("reconcile plan gave different batches on a second run", file=sys.stderr)
        return False, steps
    steps[-1]["batches"] = len(plan2.get("batches", []))
    ok, first = run("reconcile", "apply", "--mechanical")
    if not ok:
        return False, steps
    if first.get("notes_removed"):
        print(f"reconcile apply removed notes: {', '.join(first['notes_removed'])}", file=sys.stderr)
        return False, steps
    hashes = _vault_hashes(vault)
    ok, second = run("reconcile", "apply", "--mechanical")
    if not ok:
        return False, steps
    again = _vault_hashes(vault)
    changed = sorted(k for k in set(hashes) | set(again) if hashes.get(k) != again.get(k))
    if changed or second.get("links_repointed"):
        print(f"a second `reconcile apply --mechanical` changed {', '.join(changed) or 'links'}",
              file=sys.stderr)
        return False, steps
    after = score(work, only)
    worse = regressions(compare({"metrics": before}, {"metrics": after}))
    if worse:
        for r in worse:
            print(f"reconcile apply made {r['id']} worse: {r['base']!r} -> {r['new']!r}", file=sys.stderr)
        return False, steps
    print(f"Reconcile check: plan stable ({steps[1].get('batches', 0)} batches), mechanical fixes "
          "idempotent, no note lost, no score worse", file=sys.stderr)
    return True, steps


def doctrack_version(binary: str) -> str:
    proc = subprocess.run([binary, "--version"], capture_output=True, text=True)
    return (proc.stdout or proc.stderr).strip()


# ---------------------------------------------------------------------------
# Comparison
# ---------------------------------------------------------------------------


def compare(base: dict, new: dict) -> list[dict]:
    rows = []
    load_checks(EVAL_DIR / "checks")
    bm, nm = base.get("metrics", {}), new.get("metrics", {})
    for cid in sorted(set(bm) | set(nm), key=lambda k: ((nm.get(k) or bm.get(k))["group"], k)):
        b, n = bm.get(cid), nm.get(cid)
        meta = n or b
        # Validator issue kinds only appear when there is at least one issue.
        if cid.startswith("validator."):
            b = b or {**meta, "value": 0}
            n = n or {**meta, "value": 0}
        direction = REGISTRY[cid].direction if cid in REGISTRY else meta["direction"]
        tol = REGISTRY[cid].tolerance if cid in REGISTRY else meta.get("tolerance", 0)
        row = {"id": cid, "group": meta["group"], "base": b and b["value"], "new": n and n["value"],
               "direction": direction}
        if b is None:
            row["verdict"] = "new check"
        elif n is None:
            row["verdict"] = "not run"
        else:
            delta = n["value"] - b["value"]
            row["delta"] = delta
            if direction == INFO or delta == 0:
                row["verdict"] = "same" if delta == 0 else "changed"
            elif (direction == LOWER and delta > tol) or (direction == HIGHER and delta < -tol):
                row["verdict"] = "WORSE"
            elif (direction == LOWER and delta < 0) or (direction == HIGHER and delta > 0):
                row["verdict"] = "better"
            else:
                row["verdict"] = "within tolerance"
        rows.append(row)
    return rows


def _fmt(v) -> str:
    if v is None:
        return "-"
    if isinstance(v, float) and not v.is_integer():
        return f"{v:.2f}"
    return str(int(v)) if isinstance(v, float) else str(v)


def _delta(v) -> str:
    if v is None or v == 0:
        return ""
    return ("+" if v > 0 else "") + _fmt(v)


def table(headers: list[str], rows: list[list[str]], markdown: bool) -> str:
    if markdown:
        lines = ["| " + " | ".join(headers) + " |", "|" + "|".join("---" for _ in headers) + "|"]
        lines += ["| " + " | ".join(r) + " |" for r in rows]
        return "\n".join(lines)
    widths = [max(len(h), *(len(r[i]) for r in rows)) for i, h in enumerate(headers)]
    fmt = "  ".join("{:<%d}" % w for w in widths)
    out = [fmt.format(*headers), fmt.format(*("-" * w for w in widths))]
    out += [fmt.format(*r) for r in rows]
    return "\n".join(out)


def score_table(report: dict, markdown=False) -> str:
    rows = []
    for cid, m in report["metrics"].items():
        arrow = {LOWER: "lower is better", HIGHER: "higher is better", INFO: "info"}[m["direction"]]
        rows.append([m["group"], cid, _fmt(m["value"]), arrow])
    return table(["group", "metric", "value", "direction"], rows, markdown)


def compare_table(rows: list[dict], base_label: str, new_label: str, markdown=False) -> str:
    body = [[r["group"], r["id"], _fmt(r["base"]), _fmt(r["new"]), _delta(r.get("delta")), r["verdict"]]
            for r in rows]
    return table(["group", "metric", base_label, new_label, "change", "verdict"], body, markdown)


def regressions(rows: list[dict]) -> list[dict]:
    return [r for r in rows if r["verdict"] == "WORSE"]


# ---------------------------------------------------------------------------
# Commands
# ---------------------------------------------------------------------------


def cmd_run(args) -> int:
    specs = fixtures.load_specs()
    if args.fixture not in specs:
        print(f"unknown fixture {args.fixture!r}; known: {', '.join(specs)}", file=sys.stderr)
        return 2
    spec = specs[args.fixture]
    binary = shutil.which(args.doctrack) or args.doctrack
    started = time.time()
    work = fixtures.materialize(args.fixture, spec, Path(args.fixture_dir) if args.fixture_dir else None)
    try:
        steps = []
        for step in spec.get("steps", []):
            proc = subprocess.run([binary, "--json", "--root", str(work), *step],
                                  capture_output=True, text=True)
            rec = {"command": " ".join(step), "exit_code": proc.returncode}
            if proc.returncode != 0:
                rec["stderr"] = proc.stderr[-2000:]
            steps.append(rec)
            if proc.returncode != 0 and not args.keep_going:
                print(f"`doctrack {' '.join(step)}` failed:\n{proc.stderr}", file=sys.stderr)
                return 2
        metrics = score(work, args.only)
        vmetrics, vstep = validator_metrics(binary, work)
        steps.append(vstep)
        metrics.update(vmetrics)
        rmetrics, rstep = reconcile_metrics(binary, work)
        steps.append(rstep)
        metrics.update(rmetrics)
        nmetrics, nstep = nav_metrics(binary, work)
        steps.append(nstep)
        metrics.update(nmetrics)
        if args.mode_round_trip:
            ok, rt_steps, after = mode_round_trip(binary, work, args.only)
            steps.extend(rt_steps)
            if not ok:
                return 2
            changed = sorted(k for k in set(metrics) | set(after)
                             if not k.startswith("reconcile.")
                             and metrics.get(k, {}).get("value") != after.get(k, {}).get("value"))
            if changed:
                for k in changed:
                    print(f"mode round trip changed {k}: {metrics.get(k, {}).get('value')!r} -> "
                          f"{after.get(k, {}).get('value')!r}", file=sys.stderr)
                return 1
            print("Mode round trip: shared to personal and back left every score the same", file=sys.stderr)
        if args.reconcile_check:
            ok, rc_steps = reconcile_check(binary, work, args.only, score(work, args.only))
            steps.extend(rc_steps)
            if not ok:
                return 1
        report = {
            "schema": SCHEMA,
            "label": args.label or doctrack_version(binary),
            "fixture": {"name": args.fixture, "repo": spec["repo"], "commit": spec["commit"]},
            "doctrack": doctrack_version(binary),
            "steps": steps,
            "metrics": metrics,
        }
    finally:
        if args.keep:
            print(f"kept working copy at {work}", file=sys.stderr)
        else:
            shutil.rmtree(work, ignore_errors=True)
    print(f"Scored fixture {args.fixture} with {report['doctrack']} in {time.time() - started:.1f}s", file=sys.stderr)
    return _finish(report, args)


def mode_round_trip(binary: str, work: Path, only) -> tuple[bool, list[dict], dict]:
    """Move the fixture's vault to personal mode and back, then score it again.
    doctrack's data folder is a temp dir, so the user's own config is untouched."""
    data = Path(tempfile.mkdtemp(prefix="doctrack-eval-data-"))
    env = dict(os.environ, DOCTRACK_DATA_DIR=str(data))
    env.pop("DOCTRACK_VAULT", None)
    steps: list[dict] = []
    try:
        subprocess.run(["git", "config", "user.email", "eval@doctrack.invalid"], cwd=work, check=True)
        for target in ("personal", "shared"):
            proc = subprocess.run([binary, "--json", "--root", str(work), "mode", target],
                                  capture_output=True, text=True, env=env)
            rec = {"command": f"mode {target}", "exit_code": proc.returncode}
            if proc.returncode != 0:
                rec["stderr"] = proc.stderr[-2000:]
                print(f"`doctrack mode {target}` failed:\n{proc.stderr}", file=sys.stderr)
                steps.append(rec)
                return False, steps, {}
            report = json.loads(proc.stdout)
            if target == "personal" and report.get("kept_shared"):
                print("`doctrack mode personal` kept the shared vault, so there is no round trip to test",
                      file=sys.stderr)
                return False, steps, {}
            rec["files"] = report.get("files")
            steps.append(rec)
        after = score(work, only)
        vmetrics, vstep = validator_metrics(binary, work)
        steps.append(vstep)
        after.update(vmetrics)
        nmetrics, nstep = nav_metrics(binary, work)
        steps.append(nstep)
        after.update(nmetrics)
        return True, steps, after
    finally:
        shutil.rmtree(data, ignore_errors=True)


def cmd_score(args) -> int:
    root = Path(args.path)
    if root.name == ".doctrack":
        root = root.parent
    if not (root / ".doctrack").is_dir():
        print(f"no .doctrack/ vault in {root}", file=sys.stderr)
        return 2
    metrics = score(root, args.only)
    if args.doctrack:
        vmetrics, _ = validator_metrics(shutil.which(args.doctrack) or args.doctrack, root)
        metrics.update(vmetrics)
    report = {"schema": SCHEMA, "label": args.label or root.name, "path": str(root), "metrics": metrics}
    return _finish(report, args)


def _finish(report: dict, args) -> int:
    if args.out:
        Path(args.out).parent.mkdir(parents=True, exist_ok=True)
        Path(args.out).write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    if args.json:
        print(json.dumps(report, indent=2, ensure_ascii=False))
    if not args.baseline:
        if not args.json:
            print(score_table(report))
        if args.markdown:
            with open(args.markdown, "a") as fh:
                fh.write(f"### doctrack eval: {report['label']}\n\n{score_table(report, True)}\n\n")
        return 0
    base = json.loads(Path(args.baseline).read_text())
    return _report_compare(base, report, args)


def _report_compare(base: dict, new: dict, args) -> int:
    rows = compare(base, new)
    bl, nl = base.get("label", "base"), new.get("label", "new")
    if not getattr(args, "json", False):
        print(compare_table(rows, bl, nl))
    bad = regressions(rows)
    if args.markdown:
        with open(args.markdown, "a") as fh:
            fh.write(f"### doctrack eval: {bl} vs {nl}\n\n{compare_table(rows, bl, nl, True)}\n\n")
            if bad:
                fh.write("Regressions: " + ", ".join(f"`{r['id']}`" for r in bad) + "\n\n")
    if bad:
        print(f"\n{len(bad)} regression(s): " + ", ".join(r["id"] for r in bad), file=sys.stderr)
        for r in bad:
            ex = new["metrics"][r["id"]].get("examples")
            if ex:
                print(f"  {r['id']} examples: " + "; ".join(ex[:3]), file=sys.stderr)
        return 1 if getattr(args, "fail_on_regression", True) else 0
    return 0


def cmd_compare(args) -> int:
    base = json.loads(Path(args.base).read_text())
    new = json.loads(Path(args.new).read_text())
    args.json = False
    return _report_compare(base, new, args)


def _agent_report(kind: str, args, result: dict, cmd: str, binary: str) -> dict:
    return {
        "schema": SCHEMA,
        "label": args.label or doctrack_version(binary),
        "fixture": {"name": kind},
        "doctrack": doctrack_version(binary),
        "agent": agent_eval.describe_agent(cmd),
        "steps": [],
        **result,
    }


def _agent_finish(report: dict, gate: list[str], args) -> int:
    code = _finish(report, args)
    if gate:
        print(f"\nFailed: {', '.join(gate)} must be 0.", file=sys.stderr)
        return 1
    return code


def cmd_agent_resolve(args) -> int:
    binary = shutil.which(args.doctrack) or args.doctrack
    try:
        cmd = agent_eval.agent_command(args.agent)
        result = agent_eval.run_resolve(
            binary, cmd, only=args.cases, timeout=args.timeout,
            transcripts=Path(args.transcripts) if args.transcripts else None,
            oracle=args.scripted_oracle, keep=args.keep,
            log=lambda m: print(m, file=sys.stderr))
    except agent_eval.HarnessError as e:
        print(f"eval error: {e}", file=sys.stderr)
        return 2
    report = _agent_report("agent-resolve", args, result, cmd, binary)
    return _agent_finish(report, agent_eval.resolve_gate(report["metrics"]), args)


def cmd_agent_interactive(args) -> int:
    binary = shutil.which(args.doctrack) or args.doctrack
    try:
        cmd = agent_eval.agent_command(args.agent)
        result = agent_eval.run_interactive(
            binary, cmd, timeout=args.timeout, max_turns=args.max_turns,
            transcripts=Path(args.transcripts) if args.transcripts else None,
            keep=args.keep, log=lambda m: print(m, file=sys.stderr))
    except agent_eval.HarnessError as e:
        print(f"eval error: {e}", file=sys.stderr)
        return 2
    report = _agent_report("agent-interactive", args, result, cmd, binary)
    return _agent_finish(report, agent_eval.interactive_gate(report["metrics"]), args)


def _seeded_finish(report: dict, args, require_all_fixed=False) -> int:
    report.setdefault("label", args.label or "seeded")
    report.setdefault("steps", [])
    gate = seeded.gate(report["metrics"], require_all_fixed)
    code = _finish(report, args)
    if gate:
        print(f"\nFailed: {', '.join(gate)}.", file=sys.stderr)
        return 1
    return code


def cmd_seeded_build(args) -> int:
    try:
        ws, manifest = seeded.build(args.doctrack, Path(args.out_dir), fixture=args.fixture,
                                    fixture_dir=Path(args.fixture_dir) if args.fixture_dir else None,
                                    per_kind=args.per_kind, scope=args.scope,
                                    log=lambda m: print(m, file=sys.stderr))
    except agent_eval.HarnessError as e:
        print(f"eval error: {e}", file=sys.stderr)
        return 2
    print(manifest["work"])
    return 0


def cmd_seeded_score(args) -> int:
    usage = json.loads(Path(args.usage).read_text()) if args.usage else None
    try:
        report = seeded.score_run(Path(args.out_dir), usage, args.seconds)
    except agent_eval.HarnessError as e:
        print(f"eval error: {e}", file=sys.stderr)
        return 2
    return _seeded_finish(report, args)


def cmd_seeded_run(args) -> int:
    binary = shutil.which(args.doctrack) or args.doctrack
    out = Path(args.out_dir) if args.out_dir else Path(tempfile.mkdtemp(prefix="doctrack-seeded-"))
    try:
        cmd = agent_eval.agent_command(args.agent)
        report = seeded.run(binary, cmd, out, timeout=args.timeout, scope=args.scope,
                            per_kind=args.per_kind,
                            fixture_dir=Path(args.fixture_dir) if args.fixture_dir else None,
                            transcript=Path(args.transcript) if args.transcript else None,
                            log=lambda m: print(m, file=sys.stderr))
    except agent_eval.HarnessError as e:
        print(f"eval error: {e}", file=sys.stderr)
        return 2
    report["label"] = args.label or doctrack_version(binary)
    return _seeded_finish(report, args)


def cmd_seeded_selftest(args) -> int:
    binary = shutil.which(args.doctrack) or args.doctrack
    try:
        report = seeded.selftest(binary, Path(args.out_dir) if args.out_dir else None,
                                 fixture_dir=Path(args.fixture_dir) if args.fixture_dir else None,
                                 log=lambda m: print(m, file=sys.stderr))
    except agent_eval.HarnessError as e:
        print(f"eval error: {e}", file=sys.stderr)
        return 2
    if report.get("agent_exit_code"):
        print(f"the scripted agent failed:\n{report.get('agent_error', '')}", file=sys.stderr)
        return 1
    if not report.get("pass_finished"):
        print("the scripted agent left batches undone", file=sys.stderr)
        return 1
    report["label"] = args.label or "seeded selftest"
    code = _seeded_finish(report, args, require_all_fixed=True)
    if code == 0:
        print("Seeded selftest: the scripted agent fixed every fault and lost no fact", file=sys.stderr)
    return code


def cmd_list(args) -> int:
    checks = load_checks(EVAL_DIR / "checks")
    rows = [[c.group, c.id, c.direction, _fmt(c.tolerance), c.description]
            for c in sorted(checks.values(), key=lambda c: (c.group, c.id))]
    print(table(["group", "check", "direction", "tolerance", "description"], rows, args.markdown_out))
    return 0


def main(argv=None) -> int:
    p = argparse.ArgumentParser(prog="eval/run.py", description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)

    def common(sp):
        sp.add_argument("--out", help="write the JSON report here")
        sp.add_argument("--json", action="store_true", help="print the JSON report instead of a table")
        sp.add_argument("--baseline", help="compare against this report and exit 1 on a regression")
        sp.add_argument("--markdown", help="append a Markdown table to this file (e.g. $GITHUB_STEP_SUMMARY)")
        sp.add_argument("--label", help="name for this run in tables")
        sp.add_argument("--only", nargs="+", help="run only these check ids")

    r = sub.add_parser("run", help="copy a pinned fixture, run doctrack on it, and score the vault")
    r.add_argument("--doctrack", required=True, help="doctrack binary to test")
    r.add_argument("--fixture", default="cue2code", help="fixture name from eval/fixtures.json")
    r.add_argument("--fixture-dir", help="use this local checkout of the fixture instead of fetching it")
    r.add_argument("--keep", action="store_true", help="keep the working copy for inspection")
    r.add_argument("--keep-going", action="store_true", help="score even if a doctrack step fails")
    r.add_argument("--mode-round-trip", action="store_true",
                   help="after scoring, move the vault to personal mode and back and fail if any score changes")
    r.add_argument("--reconcile-check", action="store_true",
                   help="then check `reconcile plan` and `reconcile apply --mechanical`: stable plans, "
                        "idempotent fixes, no note lost, no score worse")
    common(r)
    r.set_defaults(fn=cmd_run)

    s = sub.add_parser("score", help="score an existing project's vault as it is")
    s.add_argument("path", help="project root (or its .doctrack/ folder)")
    s.add_argument("--doctrack", help="also count this binary's `validate --all` issues")
    common(s)
    s.set_defaults(fn=cmd_score)

    c = sub.add_parser("compare", help="compare two JSON reports")
    c.add_argument("base")
    c.add_argument("new")
    c.add_argument("--markdown")
    c.add_argument("--no-fail", dest="fail_on_regression", action="store_false",
                   help="print regressions but exit 0")
    c.set_defaults(fn=cmd_compare)

    def agent_common(sp):
        sp.add_argument("--doctrack", required=True, help="doctrack binary to test")
        sp.add_argument("--agent", help="agent command; reads the prompt on stdin (default: $DOCTRACK_AGENT_CMD)")
        sp.add_argument("--timeout", type=float, default=900, help="seconds per agent call")
        sp.add_argument("--transcripts", help="write the agent's output for each case to this folder")
        sp.add_argument("--keep", action="store_true", help="keep the case repos for inspection")
        common(sp)

    ar = sub.add_parser("agent-resolve", help="run an agent on the golden merge conflicts and score it")
    ar.add_argument("--cases", nargs="+", help="run only these case ids")
    ar.add_argument("--scripted-oracle", action="store_true",
                    help="give each case's answer to the agent; only for testing the harness with eval/agent/scripted_agent.py")
    agent_common(ar)
    ar.set_defaults(fn=cmd_agent_resolve)

    ai = sub.add_parser("agent-interactive", help="play a scripted person through the interactive resolve mode")
    ai.add_argument("--max-turns", type=int, default=12)
    agent_common(ai)
    ai.set_defaults(fn=cmd_agent_interactive)

    sd = sub.add_parser("seeded", help="the seeded vault eval: known faults, a full reconcile pass, a score")
    ssub = sd.add_subparsers(dest="seeded_cmd", required=True)

    def seeded_common(sp, out_required=False):
        sp.add_argument("--doctrack", required=True, help="doctrack binary to test")
        sp.add_argument("--out-dir", required=out_required,
                        help="folder for the manifest, the saved vault and the scores")
        sp.add_argument("--fixture-dir", help="use this local checkout of the fixture instead of fetching it")

    sb = ssub.add_parser("build", help="make a seeded copy of the fixture and plan the pass; prints its path")
    seeded_common(sb, out_required=True)
    sb.add_argument("--fixture", default="cue2code")
    sb.add_argument("--per-kind", type=int, default=4, help="wrong references and long summaries to add")
    sb.add_argument("--scope", choices=("seeded", "all"), default="seeded",
                    help="plan only the seeded notes and files, or the whole vault")
    sb.set_defaults(fn=cmd_seeded_build)

    ss = ssub.add_parser("score", help="score a seeded copy after an agent's pass")
    ss.add_argument("--out-dir", required=True, help="the folder `seeded build` wrote")
    ss.add_argument("--usage", help="JSON with the agent's input_tokens and output_tokens")
    ss.add_argument("--seconds", type=float, help="how long the agent took")
    common(ss)
    ss.set_defaults(fn=cmd_seeded_score)

    sr = ssub.add_parser("run", help="build a seeded copy, run an agent through the pass, and score it")
    seeded_common(sr)
    sr.add_argument("--agent", help="agent command; reads the prompt on stdin (default: $DOCTRACK_AGENT_CMD)")
    sr.add_argument("--timeout", type=float, default=7200, help="seconds for the whole pass")
    sr.add_argument("--per-kind", type=int, default=4)
    sr.add_argument("--scope", choices=("seeded", "all"), default="seeded")
    sr.add_argument("--transcript", help="write the agent's output here")
    common(sr)
    sr.set_defaults(fn=cmd_seeded_run)

    st = ssub.add_parser("selftest", help="run the scripted agent through a seeded copy to test the harness")
    seeded_common(st)
    common(st)
    st.set_defaults(fn=cmd_seeded_selftest)

    ls = sub.add_parser("list", help="list the registered checks")
    ls.add_argument("--markdown", dest="markdown_out", action="store_true")
    ls.set_defaults(fn=cmd_list)

    args = p.parse_args(argv)
    return args.fn(args)
