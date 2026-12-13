"""Which source files some note claims, by file path.

Coverage here is by path: a file counts as covered when a note's `files:`
list or a File Registry row names it (or a glob that matches it). A path that
only appears in prose doesn't count, so deleting a long imported document
doesn't change coverage. It does not check that a note describes the file's
symbols.
"""

import fnmatch

from doctrack_eval.core import HIGHER, LOWER, Context, Result, check, examples


def _covered(ctx: Context) -> set[str]:
    if hasattr(ctx, "_covered"):
        return ctx._covered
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
    ctx._covered = covered
    return covered


def _top(path: str) -> str:
    parts = path.split("/")
    # Show two levels for monorepo folders so packages/foo and packages/bar differ.
    if parts[0] in ("packages", "apps", "crates", "libs", "services") and len(parts) > 2:
        return "/".join(parts[:2])
    return parts[0] if len(parts) > 1 else "(root)"


@check("code_files_uncovered", "Tracked code files that no note's `files:` list or File Registry row names",
       direction=LOWER, group="coverage")
def uncovered(ctx: Context) -> Result:
    covered = _covered(ctx)
    missing = [f for f in ctx.code_files if f not in covered]
    by_dir: dict[str, list[int]] = {}
    for f in ctx.code_files:
        total_miss = by_dir.setdefault(_top(f), [0, 0])
        total_miss[0] += 1
        if f not in covered:
            total_miss[1] += 1
    detail = {d: {"files": t, "uncovered": m}
              for d, (t, m) in sorted(by_dir.items(), key=lambda kv: -kv[1][1]) if m}
    return Result(len(missing), examples(missing), {"by_directory": detail, "code_files": len(ctx.code_files)})


@check("code_files_covered_pct", "Percent of tracked code files that a note's `files:` list or File Registry row names",
       direction=HIGHER, tolerance=0.05, group="coverage")
def covered_pct(ctx: Context) -> Result:
    total = len(ctx.code_files)
    if not total:
        return Result(100.0)
    return Result(round(100 * len(_covered(ctx)) / total, 2))
