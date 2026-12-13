"""File references in notes, checked against the fixture's own source tree.

These checks don't use `doctrack validate`, so they still mean the same thing
when a doctrack change makes the validator louder or quieter.
"""


from doctrack_eval.core import INFO, LOWER, Context, Result, check, examples


def _classify(ctx: Context):
    exact, missing, ambiguous, suffix_only = [], [], [], []
    seen = set()
    for note, ref, where in ctx.file_refs():
        key = (note.path, ref)
        if key in seen:
            continue
        seen.add(key)
        if ctx.path_exists(ref):
            exact.append(key)
            continue
        clean = ref.removeprefix("./")
        if "/" in clean:
            hits = [f for f in ctx.tracked_files if f.endswith("/" + clean)]
        else:
            hits = ctx.basename_index.get(clean, [])
        if len(hits) > 1:
            ambiguous.append((note.path, ref, where, len(hits)))
        elif len(hits) == 1:
            suffix_only.append((note.path, ref, where, hits[0]))
        else:
            missing.append((note.path, ref, where))
    ignored = ctx.ignored(sorted({m[1].removeprefix("./") for m in missing}))
    real = [m for m in missing if m[1].removeprefix("./") not in ignored]
    gitignored = [m for m in missing if m[1].removeprefix("./") in ignored]
    return exact, real, gitignored, ambiguous, suffix_only


def _cached(ctx: Context):
    if not hasattr(ctx, "_file_ref_classes"):
        ctx._file_ref_classes = _classify(ctx)
    return ctx._file_ref_classes


@check("file_refs_missing",
       "File paths named by notes (frontmatter `files:`, File Registry rows, path-shaped code spans) "
       "that match no file in the source tree and that no .gitignore excludes",
       direction=LOWER, group="file references")
def missing(ctx: Context) -> Result:
    real = _cached(ctx)[1]
    by_where: dict[str, int] = {}
    for _, _, w in real:
        by_where[w] = by_where.get(w, 0) + 1
    return Result(len(real), examples(f"{p} ({w}): {r}" for p, r, w in real), {"by_source": by_where})


@check("file_refs_gitignored",
       "File paths named by notes that don't exist because the project's .gitignore excludes them "
       "(generated output). A validator that reports these as stale is raising false alarms",
       direction=INFO, group="file references")
def gitignored(ctx: Context) -> Result:
    items = _cached(ctx)[2]
    return Result(len(items), examples(f"{p} ({w}): {r}" for p, r, w in items))


@check("file_refs_ambiguous",
       "File paths named by notes that don't exist as written and whose file name or trailing path "
       "matches more than one tracked file",
       direction=LOWER, group="file references")
def ambiguous(ctx: Context) -> Result:
    items = _cached(ctx)[3]
    return Result(len(items), examples(f"{p} ({w}): {r} matches {n} files" for p, r, w, n in items))


@check("file_refs_suffix_only",
       "File paths named by notes that resolve only by trailing path or file name, to exactly one file",
       direction=INFO, group="file references")
def suffix_only(ctx: Context) -> Result:
    items = _cached(ctx)[4]
    return Result(len(items), examples(f"{p} ({w}): {r} -> {hit}" for p, r, w, hit in items))


def _lines(text: str) -> list[str]:
    return [" ".join(line.split()) for line in text.splitlines() if line.strip()]


@check("imported_copies_drifted",
       "Notes with `original_path` that copy the original document and no longer match it",
       direction=LOWER, group="file references")
def imported_drift(ctx: Context) -> Result:
    copies, drifted, linked, orphaned = 0, [], 0, []
    for n in ctx.notes:
        orig = n.frontmatter.get("original_path")
        if not orig:
            continue
        src = ctx.root / str(orig)
        if not src.is_file():
            orphaned.append(f"{n.path}: {orig} not found")
            continue
        src_lines = _lines(src.read_text(encoding="utf-8", errors="replace"))
        note_lines = set(_lines(n.body))
        if not src_lines:
            continue
        if len(note_lines) < 0.3 * len(src_lines):
            linked += 1  # a link note: short, points at the original
            continue
        copies += 1
        missing = [line for line in src_lines if line not in note_lines]
        extra = len(note_lines - set(src_lines) - {""})
        # Allow a couple of lines of difference for a title the importer adds.
        if len(missing) > 0 or extra > 2:
            drifted.append(f"{n.path}: {len(missing)} original lines missing, {extra} extra")
    return Result(len(drifted), examples(drifted),
                  {"copies": copies, "link_notes": linked, "original_missing": orphaned})
