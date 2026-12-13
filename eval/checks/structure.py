"""Graph structure: links that resolve, registry names with notes, one home
for each relationship."""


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


RELATIONSHIP_HEADINGS = ("relationships", "dependencies", "related", "related documentation")


@check("relationship_links_repeated",
       "Links listed both in a frontmatter link property and again in a Relationships, "
       "Dependencies or Related section of the body",
       direction=LOWER, group="structure")
def repeated(ctx: Context) -> Result:
    bad = []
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
            for raw in WIKILINK_RE.findall(secs.get(heading, "")):
                note = ctx.resolve(link_target(raw))
                key = note.path if note else link_target(raw).lower()
                if key in prop_targets:
                    bad.append(f"{n.path}: {link_target(raw)}")
    notes = {b.split(": ", 1)[0] for b in bad}
    return Result(len(bad), examples(bad), {"notes_affected": len(notes)})
