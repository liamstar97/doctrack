"""Graph structure: links that resolve, registry names with notes, one home
for each relationship."""

import re

from doctrack_eval.core import (INFO, LOWER, WIKILINK_RE, Context, Result, check, examples,
                                link_target, strip_link)


@check("notes", "Markdown notes in the vault", direction=INFO, group="structure")
def note_count(ctx: Context) -> Result:
    by_type: dict[str, int] = {}
    for n in ctx.notes:
        by_type[n.type] = by_type.get(n.type, 0) + 1
    return Result(len(ctx.notes), detail={"by_type": dict(sorted(by_type.items()))})


def _all_links(n):
    """Wikilinks in the body (outside fenced blocks) and in frontmatter values."""
    links = [m.group(1) for m in WIKILINK_RE.finditer(n.body_no_code)]

    def walk(v):
        if isinstance(v, str):
            links.extend(m.group(1) for m in WIKILINK_RE.finditer(v))
        elif isinstance(v, list):
            for x in v:
                walk(x)
        elif isinstance(v, dict):
            for x in v.values():
                walk(x)

    walk(n.frontmatter)
    return links


@check("broken_wikilinks",
       "Wikilinks (body and frontmatter) that resolve to no note or vault file by path, file name or alias",
       direction=LOWER, group="structure")
def broken(ctx: Context) -> Result:
    bad = []
    for n in ctx.notes:
        for raw in _all_links(n):
            t = link_target(raw)
            if not t:
                continue  # [[#heading]] links to the same note
            if ctx.resolve(t) or t in ctx.vault_files:
                continue
            bad.append(f"{n.path}: [[{raw}]]")
    return Result(len(bad), examples(bad))


@check("registry_components_missing",
       "Distinct component names in File Registry tables with no component note of that name",
       direction=LOWER, group="structure")
def registry_missing(ctx: Context) -> Result:
    component_stems = {n.stem.lower() for n in ctx.notes
                       if n.type == "component" or "/components/" in "/" + n.path}
    missing: dict[str, int] = {}
    for row in ctx.registry_rows:
        comp = row.get("component")
        if not comp:
            continue
        name = strip_link(comp).strip("` ")
        if not name or name in ("-", "—", "n/a"):
            continue
        stem = name.rsplit("/", 1)[-1].lower()
        if stem not in component_stems and not ctx.resolve(name):
            missing[name] = missing.get(name, 0) + 1
    return Result(len(missing), examples(f"{k} ({v} rows)" for k, v in sorted(missing.items())),
                  {"rows_affected": sum(missing.values()), "registry_rows": len(ctx.registry_rows)})


FENCE_LINE_RE = re.compile(r"^\s*(```|~~~)")
CODE_SPAN_RE = re.compile(r"(`+)(?:(?!\1).)*?\1")
# A `|` inside a wikilink that no backslash escapes.
TABLE_LINK_PIPE_RE = re.compile(r"\[\[[^\]]*?(?<!\\)\|[^\]]*?\]\]")


@check("table_links_unescaped_pipe",
       "Wikilinks in table rows whose alias pipe is not escaped ([[a|b]] instead of [[a\\|b]]); "
       "the pipe ends the cell, so the link breaks across two cells",
       direction=LOWER, group="structure")
def table_link_pipes(ctx: Context) -> Result:
    hits, notes = 0, {}
    for n in ctx.notes:
        in_fence = False
        for line in n.body.splitlines():
            if FENCE_LINE_RE.match(line):
                in_fence = not in_fence
                continue
            if in_fence or not line.lstrip().startswith("|"):
                continue
            c = len(TABLE_LINK_PIPE_RE.findall(CODE_SPAN_RE.sub("", line)))
            if c:
                hits += c
                notes[n.path] = notes.get(n.path, 0) + c
    top = sorted(notes.items(), key=lambda kv: -kv[1])
    return Result(hits, examples(f"{p}: {c}" for p, c in top), {"notes_affected": len(notes)})


RELATIONSHIP_HEADINGS = ("relationships", "dependencies", "related", "related documentation")


# Text after a link that adds nothing: separators and "and".
BARE_TAIL_RE = re.compile(r"[\s,.;:]*(?:and\s*)?")


@check("relationship_links_repeated",
       "Links in a frontmatter link property that a Relationships, Dependencies or Related "
       "section lists again with nothing added; a link followed by its own explanation is kept",
       direction=LOWER, group="structure")
def repeated(ctx: Context) -> Result:
    bad = []
    explained = 0
    for n in ctx.notes:
        prop_targets = set()
        for key, v in n.frontmatter.items():
            if key in ("aliases", "tags", "files", "summary"):
                continue
            values = v if isinstance(v, list) else [v]
            for x in values:
                if isinstance(x, str) and WIKILINK_RE.fullmatch(x.strip()):
                    note = ctx.resolve(strip_link(x))
                    prop_targets.add(note.path if note else strip_link(x).lower())
        if not prop_targets:
            continue
        secs = n.sections()
        for heading in RELATIONSHIP_HEADINGS:
            for line in secs.get(heading, "").splitlines():
                links = list(WIKILINK_RE.finditer(line))
                for i, m in enumerate(links):
                    note = ctx.resolve(link_target(m.group(1)))
                    key = note.path if note else link_target(m.group(1)).lower()
                    if key not in prop_targets:
                        continue
                    end = links[i + 1].start() if i + 1 < len(links) else len(line)
                    if BARE_TAIL_RE.fullmatch(line[m.end():end]):
                        bad.append(f"{n.path}: {link_target(m.group(1))}")
                    else:
                        explained += 1
    notes = {b.split(": ", 1)[0] for b in bad}
    return Result(len(bad), examples(bad),
                  {"notes_affected": len(notes), "explained_repeats_kept": explained})
