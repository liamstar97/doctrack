"""Frontmatter `summary` quality: present, whole, and saying the right thing."""

import re

from doctrack_eval.core import LOWER, Context, Result, check, examples, sentences

STOPWORDS = set("""
a an and are as at be by for from has have in into is it its of on or that the
this to was were which with we our not use uses used using when than then also
can will would should so such these those their there they each per via
""".split())


def needs_summary(note) -> bool:
    return note.type != "index" and note.path != "_project.md"


@check("notes_missing_summary", "Notes other than the hub with no `summary` property",
       direction=LOWER, group="summaries")
def missing(ctx: Context) -> Result:
    bad = [n.path for n in ctx.notes if needs_summary(n) and not n.summary]
    return Result(len(bad), examples(bad))


def _norm(s: str) -> str:
    s = re.sub(r"[`*_\[\]]", "", s)
    s = re.sub(r"\(\s*\)", "", s)
    return " ".join(s.lower().split())


def cut_off_reason(note) -> str | None:
    s = note.summary
    if s is None:
        return None
    if s.endswith("...") or s.endswith("…"):
        return "ends with an ellipsis"
    if not re.search(r"[.!?][\"')\]]*$", s):
        return "no closing punctuation"
    # A summary that is the start of a longer sentence in the body, with the
    # rest dropped, reads as whole but leaves out part of what the note says.
    head = _norm(s).rstrip(".!?")
    if len(head) < 20:
        return None
    for sent in sentences(note.prose):
        full = _norm(sent).rstrip(".!?")
        rest = full[len(head):].lstrip()
        # Stopping before a colon keeps a whole statement ("Runs a two-stage
        # pipeline: stage A..."), so only a dropped clause or list item counts.
        if len(full) > len(head) + 3 and full.startswith(head) and not rest.startswith(":"):
            return "drops the end of the body sentence it came from"
    return None


@check("summaries_cut_off", "Summaries that are cut short: an ellipsis, no closing punctuation, "
       "or the opening of a longer body sentence with its end dropped",
       direction=LOWER, group="summaries")
def cut_off(ctx: Context) -> Result:
    bad = [(n.path, r) for n in ctx.notes if (r := cut_off_reason(n))]
    counts: dict[str, int] = {}
    for _, r in bad:
        counts[r] = counts.get(r, 0) + 1
    return Result(len(bad), examples(f"{p}: {r}" for p, r in bad), {"by_reason": counts})


def _words(text: str) -> set[str]:
    return {w for w in re.findall(r"[a-z][a-z0-9_-]+", _norm(text)) if len(w) > 2 and w not in STOPWORDS}


@check("decision_summaries_describe_context",
       "Decision notes whose summary shares more words with the Context section than with the "
       "Decision section, or has no summary",
       direction=LOWER, group="summaries")
def decision_context(ctx: Context) -> Result:
    bad, checked = [], 0
    for n in ctx.notes:
        if n.type != "decision" and not n.path.startswith("decisions/"):
            continue
        secs = n.sections()
        decision = secs.get("decision", "")
        context = secs.get("context", "")
        if not decision:
            continue
        checked += 1
        if not n.summary:
            bad.append(f"{n.path}: no summary")
            continue
        sw = _words(n.summary)
        if not sw:
            bad.append(f"{n.path}: summary has no content words")
            continue
        d = len(sw & _words(decision)) / len(sw)
        c = len(sw & _words(context)) / len(sw)
        if c > d or d < 0.3:
            bad.append(f"{n.path}: decision overlap {d:.2f}, context overlap {c:.2f}")
    return Result(len(bad), examples(bad), {"decisions_checked": checked})
