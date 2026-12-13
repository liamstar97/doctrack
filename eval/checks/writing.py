"""Breaks of skills/doctrack/references/writing.md that a script can count.

Each check reads note prose (no frontmatter, fences, inline code, headings or
tables) plus the `summary` property, which agents and Bases views show.
Notes marked `generated: true` are skipped, as `doctrack validate` skips them.
"""

import re

from doctrack_eval.core import LOWER, Context, Result, check, examples, sentences


def _texts(ctx: Context):
    # A generated note's prose is the generator's to fix (`generated: true`).
    for n in ctx.notes:
        if n.generated:
            continue
        yield n, n.prose
        if n.summary:
            yield n, n.summary


# Rule 13: em dash, en dash, or a spaced hyphen standing in for a dash.
# A digit range like "1-5" is a hyphen, not a dash, so it doesn't count.
DASH_RE = re.compile(r"[—–]|(?<=\w) - (?=\w)")


@check("prose_dashes", "Rule 13: em dashes, en dashes and spaced hyphens used as dashes in prose",
       direction=LOWER, group="writing")
def dashes(ctx: Context) -> Result:
    hits, notes = 0, {}
    for n, text in _texts(ctx):
        c = len(DASH_RE.findall(text))
        if c:
            hits += c
            notes[n.path] = notes.get(n.path, 0) + c
    top = sorted(notes.items(), key=lambda kv: -kv[1])
    return Result(hits, examples(f"{p}: {c}" for p, c in top), {"notes_affected": len(notes)})


# Rule 33: spell out arrows. Only arrows between words count, so a Mermaid
# edge or a code sample (already stripped) never does.
ARROW_RE = re.compile(r"(?<=\S)\s*(?:->|=>|→|⇒|<-|←)\s*(?=\S)")


@check("prose_arrows", "Rule 33: arrows used as words in prose (->, =>, and their Unicode forms)",
       direction=LOWER, group="writing")
def arrows(ctx: Context) -> Result:
    hits, notes = 0, {}
    for n, text in _texts(ctx):
        c = len(ARROW_RE.findall(text))
        if c:
            hits += c
            notes[n.path] = notes.get(n.path, 0) + c
    top = sorted(notes.items(), key=lambda kv: -kv[1])
    return Result(hits, examples(f"{p}: {c}" for p, c in top), {"notes_affected": len(notes)})


LONG = 40


@check("long_sentences", f"Rule 28: sentences in prose longer than {LONG} words",
       direction=LOWER, group="writing")
def long_sentences(ctx: Context) -> Result:
    hits = []
    for n, text in _texts(ctx):
        for s in sentences(text):
            words = len(s.split())
            if words > LONG:
                hits.append(f"{n.path}: {words} words")
    return Result(len(hits), examples(hits))


@check("prose_words", "Words of prose and summaries the writing checks read. Use it to read the "
       "writing counts as a rate when a change adds or removes text", direction="info", group="writing")
def prose_words(ctx: Context) -> Result:
    return Result(sum(len(text.split()) for _, text in _texts(ctx)))
