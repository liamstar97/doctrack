"""Code names in notes that don't exist in the source."""

import re

from doctrack_eval.core import INLINE_CODE_RE, LOWER, Context, Result, check, examples

# A span that looks like one symbol: `fooBar`, `FooBar`, `foo_bar`, `Foo.bar()`.
SYMBOL_RE = re.compile(r"[A-Za-z_$][\w$]*(?:\.[A-Za-z_$][\w$]*)*(?:\(\))?")


def _symbol_parts(span: str) -> list[str] | None:
    s = span.strip()
    if not SYMBOL_RE.fullmatch(s):
        return None
    s = s.removesuffix("()")
    parts = s.split(".")
    last = parts[-1]
    # Skip plain words and constants that read as prose ("true", "stdio", "JSON").
    looks_like_code = (
        span.strip().endswith("()")
        or "_" in last.strip("_")
        or re.search(r"[a-z][A-Z]", last)
        or re.fullmatch(r"[A-Z][a-z]+[A-Z]\w*", last)
    )
    if not looks_like_code or len(last) < 4:
        return None
    return parts


@check("code_names_missing",
       "Distinct symbol-like code spans in note prose (camelCase, PascalCase with two words, "
       "snake_case, or a call like `name()`) that appear nowhere in the tracked source",
       direction=LOWER, group="accuracy")
def missing_names(ctx: Context) -> Result:
    names: dict[str, str] = {}
    total = set()
    for n in ctx.notes:
        for m in INLINE_CODE_RE.finditer(n.body_no_code):
            parts = _symbol_parts(m.group(0)[1:-1])
            if not parts:
                continue
            key = ".".join(parts)
            total.add(key)
            if all(p in ctx.source_identifiers for p in parts):
                continue
            names.setdefault(key, n.path)
    return Result(len(names), examples(f"{k} ({p})" for k, p in sorted(names.items())),
                  {"symbols_checked": len(total)})
