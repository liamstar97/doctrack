"""Note shape for people: bullets and lists short enough to skim.

The limits match `doctrack validate` (crates/dt-index/src/shape.rs).
"""

import re

from doctrack_eval.core import FENCE_RE, INFO, LOWER, Context, Result, check, examples

BULLET_MAX_WORDS = 60
LIST_MAX_ITEMS = 15

ITEM_RE = re.compile(r"^(\s*)(?:[-*+]|\d{1,3}[.)])\s+(.*)$")


def _indent(line: str) -> int:
    return len(line) - len(line.lstrip(" \t"))


def shape(body: str) -> tuple[list[int], list[int]]:
    """Word counts of bullets over the limit, and item counts of lists over
    the limit. Fenced code and `>` callouts are skipped."""
    text = FENCE_RE.sub("\n", body)
    long_bullets: list[int] = []
    long_lists: list[int] = []
    bullet: int | None = None
    top: int | None = None
    items = 0

    def close_bullet():
        nonlocal bullet
        if bullet is not None and bullet > BULLET_MAX_WORDS:
            long_bullets.append(bullet)
        bullet = None

    def close_list():
        nonlocal top, items
        if top is not None and items > LIST_MAX_ITEMS:
            long_lists.append(items)
        top, items = None, 0

    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith(">"):
            close_bullet()
            close_list()
            continue
        if not stripped:
            close_bullet()
            continue
        m = ITEM_RE.match(line)
        if m:
            close_bullet()
            ind = _indent(line)
            if top is None:
                top, items = ind, 1
            elif ind <= top:
                items += 1
            bullet = len(m.group(2).split())
            continue
        if bullet is not None and _indent(line) > 0:
            bullet += len(stripped.split())
            continue
        if top is not None and _indent(line) > 0:
            continue
        close_bullet()
        close_list()
    close_bullet()
    close_list()
    return long_bullets, long_lists


@check("bullets_over_60_words",
       "Bullets over 60 words, wrapped lines included; doctrack validate warns about these (LONG BULLET)",
       direction=LOWER, group="readability")
def long_bullets(ctx: Context) -> Result:
    bad = []
    count = 0
    for n in ctx.notes:
        b, _ = shape(n.body)
        count += len(b)
        if b:
            bad.append(f"{n.path} ({len(b)}, longest {max(b)} words)")
    return Result(count, examples(bad), {"notes": len(bad)})


@check("lists_over_15_items",
       "Lists with more than 15 top-level items; doctrack validate warns about these (LONG LIST)",
       direction=LOWER, group="readability")
def long_lists(ctx: Context) -> Result:
    bad = []
    count = 0
    for n in ctx.notes:
        _, lists = shape(n.body)
        count += len(lists)
        if lists:
            bad.append(f"{n.path} ({max(lists)} items)")
    return Result(count, examples(bad), {"notes": len(bad)})


@check("notes_with_at_a_glance",
       "Notes that open with a summary callout (`> [!abstract]`, `[!summary]` or `[!tldr]`) before their first section",
       direction=INFO, group="readability")
def at_a_glance(ctx: Context) -> Result:
    have = 0
    for n in ctx.notes:
        head = re.split(r"^## ", n.body, maxsplit=1, flags=re.MULTILINE)[0]
        if re.search(r"^>\s*\[!(abstract|summary|tldr)\]", head, re.MULTILINE | re.IGNORECASE):
            have += 1
    return Result(have, [], {"of_notes": len(ctx.notes)})
