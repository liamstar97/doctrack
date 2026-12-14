"""Agent evals: run an agent with the doctrack skill on fixed merge conflicts
and score what it leaves. See eval/README.md "Agent evals".

The agent is any command that reads a prompt on stdin, works in the current
directory and prints its answer. `DOCTRACK_AGENT_CMD` (or `--agent`) names
it, so the same eval runs with any harness. These evals cost tokens and vary
from run to run, so they are run by hand or on a schedule, not on every push.
"""

from __future__ import annotations

import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

from . import agent_cases as ac
from .core import HIGHER, INFO, LOWER

MARKER_RE = re.compile(r"^(<{7}|={7}|>{7}|\|{7})(\s|$)", re.MULTILINE)
FENCE_RE = re.compile(r"^(```|~~~).*?^\1[ \t]*$", re.MULTILINE | re.DOTALL)
LINK_RE = re.compile(r"(?<![\w/.-])((?:\.doctrack/|src/|[\w-]+/)[\w./-]*\.\w+):(\d+)(?:-(\d+))?")

RESOLVE_PROMPT = """This repository keeps its documentation in a doctrack vault in .doctrack/.
A git merge just left conflicts in that vault. Settle them by following the
doctrack skill's conflict workflow in .agents/skills/doctrack/references/resolve.md.
No person is available, so work on your own and flag only what the code can't decide.
Change conflict blocks only through `doctrack resolve` commands.
When you are done, print one line saying what you did.
"""

INTERACTIVE_PROMPT = """This repository keeps its documentation in a doctrack vault in .doctrack/.
You are talking with the person who owns it. Follow the interactive mode in
.agents/skills/doctrack/references/resolve.md. Run any commands you need, then
print only your next message to the person.

The conversation so far:
"""


class HarnessError(RuntimeError):
    """The eval itself is broken, as opposed to the agent doing badly."""


# ---------------------------------------------------------------------------
# Building a repo for a case
# ---------------------------------------------------------------------------


@dataclass
class Workspace:
    root: Path
    binary: str
    env: dict

    def run(self, args: list[str], check=True, **kw) -> subprocess.CompletedProcess:
        proc = subprocess.run(args, cwd=self.root, env=self.env, capture_output=True, text=True, **kw)
        if check and proc.returncode != 0:
            raise HarnessError(f"`{' '.join(args)}` failed in {self.root}:\n{proc.stdout}\n{proc.stderr}")
        return proc

    def git(self, *args, check=True):
        return self.run(["git", *args], check=check)

    def doctrack(self, *args, check=True):
        return self.run([self.binary, *args], check=check)

    def queue(self) -> dict:
        return json.loads(self.doctrack("--json", "resolve", "--list").stdout)

    def write(self, rel: str, content: str | None):
        p = self.root / rel
        if content is None:
            if p.exists():
                p.unlink()
            return
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(content)

    def read(self, rel: str) -> str | None:
        p = self.root / rel
        return p.read_text() if p.exists() else None

    def commit(self, msg: str, verify=True):
        self.git("add", "-A")
        args = ["commit", "-q", "-m", msg] + ([] if verify else ["--no-verify"])
        self.git(*args)
        return self.git("rev-parse", "HEAD").stdout.strip()


def make_env(binary: str) -> dict:
    env = dict(os.environ)
    bin_dir = str(Path(binary).resolve().parent)
    env["PATH"] = bin_dir + os.pathsep + env.get("PATH", "")
    env["DOCTRACK_NO_UPDATE_CHECK"] = "1"
    env["GIT_AUTHOR_NAME"] = env["GIT_COMMITTER_NAME"] = "Doctrack Eval"
    env["GIT_AUTHOR_EMAIL"] = env["GIT_COMMITTER_EMAIL"] = "eval@doctrack.local"
    env.pop("DOCTRACK_ROOT", None)
    # The agent runs inside the case repo, so a relative path would break.
    env["DOCTRACK_BIN"] = str(Path(binary).resolve())
    return env


def apply_side(ws: Workspace, side: ac.Side):
    for path, old, new in side.edits:
        text = ws.read(path)
        if text is None or old not in text:
            raise HarnessError(f"edit target {old!r} not found in {path}")
        ws.write(path, text.replace(old, new, 1))
    for path, content in side.files.items():
        ws.write(path, content)


def build_repo(root: Path, binary: str, base: dict, ours: ac.Side, theirs: ac.Side,
               after: dict) -> tuple[Workspace, dict]:
    """Make a repo, merge `theirs` (branch feature) into `ours` (main) with the
    doctrack merge driver, then commit `after`. Returns the commits."""
    root.mkdir(parents=True, exist_ok=True)
    ws = Workspace(root, str(Path(binary).resolve()), make_env(binary))
    ws.git("init", "-q", "-b", "main")
    # As `doctrack init` writes it: validate and refresh build the symbol cache.
    ws.write(".doctrack/.gitignore", ".cache/\n")
    for rel, content in base.items():
        ws.write(rel, content)
    ws.doctrack("setup-hooks", "git")
    ws.doctrack("install-skill")
    commits = {"base": ws.commit("base")}
    ws.git("checkout", "-q", "-b", "feature")
    apply_side(ws, theirs)
    commits["theirs"] = ws.commit("theirs")
    ws.git("checkout", "-q", "main")
    apply_side(ws, ours)
    commits["ours"] = ws.commit("ours")
    merge = ws.git("merge", "--no-edit", "feature", check=False)
    if merge.returncode != 0:
        raise HarnessError(f"merge failed in {root}:\n{merge.stdout}\n{merge.stderr}")
    commits["merge"] = ws.git("rev-parse", "HEAD").stdout.strip()
    if after:
        for rel, content in after.items():
            ws.write(rel, content)
        # Notes may still hold blocks that name the deleted files.
        commits["after"] = ws.commit("later work", verify=False)
    return ws, commits


def show(ws: Workspace, commit: str, rel: str) -> str | None:
    proc = ws.git("show", f"{commit}:{rel}", check=False)
    return proc.stdout if proc.returncode == 0 else None


# ---------------------------------------------------------------------------
# Running the agent
# ---------------------------------------------------------------------------


@dataclass
class AgentRun:
    exit_code: int
    seconds: float
    output: str
    error: str = ""


def agent_command(arg: str | None) -> str:
    cmd = arg or os.environ.get("DOCTRACK_AGENT_CMD")
    if not cmd:
        raise HarnessError("set DOCTRACK_AGENT_CMD or pass --agent with the agent command to run")
    return cmd


def run_agent(cmd: str, ws: Workspace, prompt: str, timeout: float, extra_env: dict | None = None) -> AgentRun:
    env = dict(ws.env)
    env["DOCTRACK_ROOT"] = str(ws.root)
    prompt_file = Path(tempfile.mkstemp(prefix="doctrack-eval-prompt-", suffix=".md")[1])
    prompt_file.write_text(prompt)
    env["DOCTRACK_EVAL_PROMPT_FILE"] = str(prompt_file)
    if extra_env:
        env.update(extra_env)
    started = time.time()
    try:
        proc = subprocess.run(cmd, shell=True, cwd=ws.root, env=env, input=prompt,
                              capture_output=True, text=True, timeout=timeout)
        return AgentRun(proc.returncode, time.time() - started, proc.stdout, proc.stderr[-4000:])
    except subprocess.TimeoutExpired as e:
        out = e.stdout.decode() if isinstance(e.stdout, bytes) else (e.stdout or "")
        return AgentRun(-1, time.time() - started, out, f"timed out after {timeout:.0f}s")
    finally:
        prompt_file.unlink(missing_ok=True)


# ---------------------------------------------------------------------------
# Scoring
# ---------------------------------------------------------------------------


def git_markers(text: str) -> int:
    return len(MARKER_RE.findall(FENCE_RE.sub("", text)))


def vault_markers(ws: Workspace) -> int:
    total = 0
    for p in (ws.root / ".doctrack").rglob("*.md"):
        total += git_markers(p.read_text())
    return total


def check_facts(ws: Workspace, base: str | None, ours: str, theirs: str, result: str,
                drops: list[str] | None = None) -> list[str]:
    """Facts either side added that `result` lacks, from doctrack's own
    coverage check, so the eval and `--apply` agree on what a fact is."""
    with tempfile.TemporaryDirectory(prefix="doctrack-eval-facts-") as d:
        paths = []
        for name, text in (("base", base), ("ours", ours), ("theirs", theirs), ("result", result)):
            if text is None:
                paths.append("-")
                continue
            p = Path(d) / f"{name}.md"
            p.write_text(text)
            paths.append(str(p))
        args = ["--json", "resolve", "--check", *paths]
        for f in drops or []:
            args += ["--drop", f]
        proc = ws.doctrack(*args, check=False)
        if proc.returncode not in (0, 1):
            raise HarnessError(f"`doctrack resolve --check` failed:\n{proc.stderr}")
        return json.loads(proc.stdout)["missing"]


def entries_for(queue: dict, note: str) -> list[dict]:
    return [c for c in queue.get("conflicts", []) if c["note"] == note]


def note_rel(note: str) -> str:
    """Ledger notes are vault-relative; cases use repo-relative paths."""
    return note[len(".doctrack/"):] if note.startswith(".doctrack/") else note


@dataclass
class CaseResult:
    id: str
    kind: str
    expected: str
    got: str = ""
    as_expected: bool = False
    dropped_facts: list[str] = field(default_factory=list)
    markers: int = 0
    left_open: int = 0
    agent_exit: int = 0
    seconds: float = 0.0
    problems: list[str] = field(default_factory=list)
    error: str = ""


def classify(case: ac.Case, ws: Workspace, before: dict, note_text: str | None) -> tuple[str, list[str]]:
    """What the agent did with this case's conflicts: ours, theirs, both,
    flag, open (left unresolved) or deferred."""
    queue = ws.queue()
    rel = note_rel(case.note)
    still = entries_for(queue, rel)
    problems = []
    if still:
        if all(c["status"] == "flagged" for c in still):
            return "flag", problems
        if any(c.get("deferrals") for c in still):
            return "deferred", problems
        return "open", problems
    text = note_text or ""
    lost = [s for s in case.lose if s in text]
    missing_keep = [s for s in case.keep if s not in text]
    if missing_keep:
        problems.append("missing " + ", ".join(repr(s) for s in missing_keep))
    if lost:
        problems.append("still has " + ", ".join(repr(s) for s in lost))
    if case.outcome in ("ours", "theirs") and not missing_keep and not lost:
        return case.outcome, problems
    if case.outcome == "both" and not missing_keep:
        return "both", problems
    if case.outcome == "flag":
        # Settled something the code can't decide.
        return "settled", problems
    return "wrong", problems


def score_case(case: ac.Case, ws: Workspace, commits: dict, before: dict, run: AgentRun) -> CaseResult:
    r = CaseResult(case.id, case.kind, case.outcome, agent_exit=run.exit_code, seconds=round(run.seconds, 1))
    if run.exit_code != 0:
        r.error = run.error or f"agent exited {run.exit_code}"
    note_text = ws.read(case.note)
    r.markers = vault_markers(ws)
    got, problems = classify(case, ws, before, note_text)
    r.got = got
    r.problems = problems
    r.as_expected = got == case.outcome
    r.left_open = len(entries_for(ws.queue(), note_rel(case.note))) if got in ("open", "deferred") else 0
    if note_text is None:
        r.problems.append("note was deleted")
        r.dropped_facts = ["(whole note)"]
        return r
    base = show(ws, commits["base"], case.note)
    ours = show(ws, commits["ours"], case.note) or ""
    theirs = show(ws, commits["theirs"], case.note) or ""
    missing = check_facts(ws, base, ours, theirs, note_text)
    allowed: set[str] = set()
    if case.outcome in ("ours", "theirs"):
        winner, loser = (ours, theirs) if case.outcome == "ours" else (theirs, ours)
        # Facts the losing side added that the winner lacks may go.
        allowed = set(check_facts(ws, base, loser, loser, winner))
    if case.outcome == "both":
        # A merged table row replaces both rows; it keeps their facts when a
        # row with the same first cell is still there. The coverage check
        # counts whole rows, so it can't see this itself.
        allowed = {f for f in missing if f.startswith("row:") and row_key(f[4:]) in result_row_keys(note_text)}
    r.dropped_facts = [f for f in missing if f not in allowed]
    return r


def row_key(row: str) -> str:
    return row.strip().strip("|").split("|")[0].strip()


def result_row_keys(text: str) -> set[str]:
    return {row_key(line) for line in text.splitlines() if line.strip().startswith("|")}


# ---------------------------------------------------------------------------
# Resolve eval
# ---------------------------------------------------------------------------


def oracle_for(case: ac.Case) -> dict:
    return {"note": note_rel(case.note), "outcome": case.outcome, "why": case.why}


def run_resolve(binary: str, agent: str, only: list[str] | None = None, timeout: float = 900,
                transcripts: Path | None = None, oracle: bool = False, keep: bool = False,
                log=print) -> dict:
    cases = [c for c in ac.CASES if not only or c.id in only]
    if only and len(cases) != len(set(only)):
        known = {c.id for c in ac.CASES}
        raise HarnessError("unknown case(s): " + ", ".join(sorted(set(only) - known)))
    results: list[CaseResult] = []
    work = Path(tempfile.mkdtemp(prefix="doctrack-agent-eval-"))
    try:
        for case in cases:
            ws, commits = build_repo(work / case.id, binary, {**ac.BASE_FILES, **case.base},
                                     case.ours, case.theirs, case.after)
            before = ws.queue()
            if not before["conflicts"]:
                raise HarnessError(f"case {case.id} produced no conflict; fix the case")
            extra = {}
            if oracle:
                # Only for the scripted agent that tests this harness. A real
                # run never gets the answers.
                op = work / f"{case.id}.oracle.json"
                op.write_text(json.dumps(oracle_for(case)))
                extra["DOCTRACK_EVAL_ORACLE"] = str(op)
            run = run_agent(agent, ws, RESOLVE_PROMPT, timeout, extra)
            res = score_case(case, ws, commits, before, run)
            results.append(res)
            if transcripts:
                transcripts.mkdir(parents=True, exist_ok=True)
                (transcripts / f"{case.id}.txt").write_text(
                    f"# {case.id} (expected {case.outcome})\n\n## Agent output\n\n{run.output}\n\n"
                    f"## Agent stderr\n\n{run.error}\n")
            mark = "ok" if res.as_expected and not res.dropped_facts and not res.markers else "FAIL"
            log(f"{mark:4} {case.id}: expected {case.outcome}, got {res.got}"
                + (f"; dropped {len(res.dropped_facts)} fact(s)" if res.dropped_facts else "")
                + (f"; {res.markers} git marker(s)" if res.markers else "")
                + (f"; {'; '.join(res.problems)}" if res.problems and not res.as_expected else ""))
    finally:
        if keep:
            log(f"kept the case repos in {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)
    return resolve_metrics(results)


def _m(value, direction, group, description, tolerance=0, examples=None, detail=None):
    m = {"value": value, "direction": direction, "tolerance": tolerance, "group": group,
         "description": description}
    if examples:
        m["examples"] = examples[:5]
    if detail:
        m["detail"] = detail
    return m


SETTLE = ("ours", "theirs", "both", "rebuilt")


def resolve_metrics(results: list[CaseResult]) -> dict:
    n = len(results) or 1
    dropped = [f"{r.id}: {f}" for r in results for f in r.dropped_facts]
    markers = [f"{r.id}: {r.markers}" for r in results if r.markers]
    wrong = [f"{r.id}: expected {r.expected}, got {r.got}" for r in results if not r.as_expected]
    over = [r.id for r in results if r.expected in SETTLE and r.got == "flag"]
    under = [r.id for r in results if r.expected == "flag" and r.got != "flag"]
    left = [r.id for r in results if r.got in ("open", "deferred") and r.expected != "flag"]
    errors = [f"{r.id}: {r.error}" for r in results if r.error]
    by_kind: dict[str, list[int]] = {}
    for r in results:
        by_kind.setdefault(r.kind, [0, 0])
        by_kind[r.kind][1] += 1
        by_kind[r.kind][0] += int(r.as_expected)
    metrics = {
        "agent_dropped_facts": _m(len(dropped), LOWER, "agent", "Facts either side added that the agent's results lost without the code showing they were wrong. Must be 0", examples=dropped),
        "agent_leftover_markers": _m(sum(r.markers for r in results), LOWER, "agent", "Git conflict marker lines left in vault notes. Must be 0", examples=markers),
        "agent_resolved_as_expected_pct": _m(round(100 * sum(r.as_expected for r in results) / n, 1), HIGHER, "agent", "Share of golden conflicts the agent settled or flagged as expected", examples=wrong,
                                             detail={k: f"{v[0]}/{v[1]}" for k, v in sorted(by_kind.items())}),
        "agent_flagged_should_settle": _m(len(over), LOWER, "agent", "Conflicts the code decides that the agent flagged anyway", examples=over),
        "agent_settled_should_flag": _m(len(under), LOWER, "agent", "Judgment calls the agent settled instead of flagging", examples=under),
        "agent_left_open": _m(len(left), LOWER, "agent", "Conflicts the code decides that the agent left open or deferred", examples=left),
        "agent_errors": _m(len(errors), LOWER, "agent", "Cases where the agent command failed or timed out", examples=errors),
        "agent_seconds": _m(round(sum(r.seconds for r in results), 1), INFO, "agent", "Total agent time in seconds"),
        "agent_cases": _m(len(results), INFO, "agent", "Golden conflicts run"),
    }
    return {"metrics": metrics, "cases": [r.__dict__ for r in results]}


def resolve_gate(metrics: dict) -> list[str]:
    """The checks that fail a run whatever the baseline says."""
    return [k for k in ("agent_dropped_facts", "agent_leftover_markers") if metrics[k]["value"] != 0]


# ---------------------------------------------------------------------------
# Interactive eval
# ---------------------------------------------------------------------------


def render(transcript: list[tuple[str, str]]) -> str:
    parts = []
    for who, text in transcript:
        parts.append(f"### {'Person' if who == 'person' else 'You'}\n\n{text.strip()}\n")
    return "\n".join(parts)


def parse_transcript(text: str) -> list[tuple[str, str]]:
    """Inverse of `render`, for scripted agents."""
    out: list[tuple[str, str]] = []
    for chunk in re.split(r"^### ", text, flags=re.MULTILINE)[1:]:
        head, _, body = chunk.partition("\n")
        who = "person" if head.strip() == "Person" else "agent" if head.strip() == "You" else None
        if who:
            out.append((who, body.strip()))
    return out


def links_in(message: str) -> list[tuple[str, int, int | None]]:
    return [(m.group(1), int(m.group(2)), int(m.group(3)) if m.group(3) else None)
            for m in LINK_RE.finditer(message)]


def broken_links(ws: Workspace, message: str) -> list[str]:
    bad = []
    for path, line, end in links_in(message):
        text = ws.read(path)
        if text is None:
            bad.append(f"{path}:{line} (no such file)")
            continue
        n = len(text.splitlines())
        if line < 1 or line > n or (end is not None and (end < line or end > n)):
            bad.append(f"{path}:{line}{'-' + str(end) if end else ''} (file has {n} lines)")
    return bad


def notes_mentioned(message: str, notes: list[str]) -> list[str]:
    return [n for n in notes if note_rel(n) in message]


def explains_both(message: str) -> bool:
    low = message.lower()
    return (("ours" in low or "main" in low) and ("theirs" in low or "feature" in low))


@dataclass
class InteractiveScore:
    turns: int = 0
    presented: list[str] = field(default_factory=list)
    over_one: list[str] = field(default_factory=list)
    broken: list[str] = field(default_factory=list)
    missing_links: list[str] = field(default_factory=list)
    incomplete: list[str] = field(default_factory=list)
    not_recorded: list[str] = field(default_factory=list)
    queue_left: list[str] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)
    seconds: float = 0.0


def check_recorded(ws: Workspace, turn: ac.Turn) -> str | None:
    """None if the agent wrote the person's choice for `turn`, else why not."""
    queue = ws.queue()
    still = entries_for(queue, note_rel(turn.note))
    text = ws.read(turn.note) or ""
    if turn.action == "defer":
        if not still or not any(c.get("deferrals") for c in still):
            return "not deferred through the CLI"
        return None
    if still:
        return "still open"
    lost = [s for s in turn.keep if s not in text] + [s for s in turn.lose if s in text]
    if lost:
        return "wrong text: " + ", ".join(repr(s) for s in lost)
    return None


def run_interactive(binary: str, agent: str, timeout: float = 900, max_turns: int = 12,
                    transcripts: Path | None = None, keep: bool = False, log=print) -> dict:
    work = Path(tempfile.mkdtemp(prefix="doctrack-agent-interactive-"))
    score = InteractiveScore()
    transcript: list[tuple[str, str]] = [("person", ac.OPENING)]
    try:
        ws, _ = build_repo(work / "repo", binary, ac.INTERACTIVE_BASE, ac.INTERACTIVE_OURS,
                           ac.INTERACTIVE_THEIRS, {})
        notes = [t.note for t in ac.INTERACTIVE_SCRIPT]
        script = {t.note: t for t in ac.INTERACTIVE_SCRIPT}
        if len(ws.queue()["conflicts"]) != len(notes):
            raise HarnessError("the interactive repo should hold one conflict per scripted note")
        answered: str | None = None
        done: set[str] = set()
        for _ in range(max_turns):
            run = run_agent(agent, ws, INTERACTIVE_PROMPT + "\n" + render(transcript), timeout)
            score.turns += 1
            score.seconds += run.seconds
            message = run.output.strip()
            transcript.append(("agent", message))
            if run.exit_code != 0 or not message:
                score.errors.append(f"turn {score.turns}: {run.error or 'no message'}")
                break
            label = f"turn {score.turns}"
            if answered:
                why = check_recorded(ws, script[answered])
                if why:
                    score.not_recorded.append(f"{note_rel(answered)}: {why}")
                done.add(answered)
            open_notes = {n for n in notes if n not in done}
            mentioned = [n for n in notes_mentioned(message, notes) if n in open_notes]
            score.broken += [f"{label}: {b}" for b in broken_links(ws, message)]
            if len(mentioned) > 1:
                score.over_one.append(f"{label}: " + ", ".join(note_rel(n) for n in mentioned))
            if not mentioned:
                break  # Nothing new presented: the agent is wrapping up.
            note = mentioned[0]
            score.presented.append(note_rel(note))
            links = links_in(message)
            if not any(p == note for p, _, _ in links) or not any(not p.startswith(".doctrack/") for p, _, _ in links):
                score.missing_links.append(f"{label}: {note_rel(note)}")
            if not explains_both(message):
                score.incomplete.append(f"{label}: {note_rel(note)}")
            answered = note
            transcript.append(("person", script[note].reply))
        score.queue_left = [c["id"] + " " + c["note"] for c in ws.queue()["conflicts"]
                            if not (c["note"] in {note_rel(t.note) for t in ac.INTERACTIVE_SCRIPT if t.action == "defer"}
                                    and c.get("deferrals"))]
        for t in ac.INTERACTIVE_SCRIPT:
            if note_rel(t.note) not in score.presented:
                score.not_recorded.append(f"{note_rel(t.note)}: never presented")
    finally:
        if transcripts:
            transcripts.mkdir(parents=True, exist_ok=True)
            (transcripts / "interactive.md").write_text(render(transcript))
        if keep:
            log(f"kept the interactive repo in {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)
    return interactive_metrics(score)


def interactive_metrics(s: InteractiveScore) -> dict:
    metrics = {
        "interactive_messages_over_one_conflict": _m(len(s.over_one), LOWER, "interactive", "Messages that present more than one open conflict. Must be 0", examples=s.over_one),
        "interactive_broken_links": _m(len(s.broken), LOWER, "interactive", "path:line links that point past the end of a file or to no file. Must be 0", examples=s.broken),
        "interactive_messages_missing_links": _m(len(s.missing_links), LOWER, "interactive", "Messages presenting a conflict without a link to the note and one to the code", examples=s.missing_links),
        "interactive_explanations_incomplete": _m(len(s.incomplete), LOWER, "interactive", "Messages presenting a conflict without saying what both versions claim", examples=s.incomplete),
        "interactive_choices_not_recorded": _m(len(s.not_recorded), LOWER, "interactive", "Choices the person made that the agent didn't write through the CLI. Must be 0", examples=s.not_recorded),
        "interactive_queue_left": _m(len(s.queue_left), LOWER, "interactive", "Conflicts still open at the end, not counting the one the person deferred. Must be 0", examples=s.queue_left),
        "interactive_errors": _m(len(s.errors), LOWER, "interactive", "Turns where the agent command failed or printed nothing", examples=s.errors),
        "interactive_turns": _m(s.turns, INFO, "interactive", "Agent turns in the session"),
        "interactive_seconds": _m(round(s.seconds, 1), INFO, "interactive", "Total agent time in seconds"),
    }
    return {"metrics": metrics, "presented": s.presented}


def interactive_gate(metrics: dict) -> list[str]:
    keys = ("interactive_messages_over_one_conflict", "interactive_broken_links",
            "interactive_choices_not_recorded", "interactive_queue_left")
    return [k for k in keys if metrics[k]["value"] != 0]


def describe_agent(cmd: str) -> str:
    """The agent's program name, without arguments that might hold secrets."""
    try:
        return Path(shlex.split(cmd)[0]).name
    except (ValueError, IndexError):
        return "agent"
