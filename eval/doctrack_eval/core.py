"""Shared model for the doctrack vault evaluator.

A check is a function that takes a `Context` and returns a `Result`. Checks
register themselves with the `@check` decorator; `load_checks()` imports every
module in `eval/checks/` so a new file there is picked up without any wiring.
"""

from __future__ import annotations

import fnmatch
import importlib.util
import re
import subprocess
from dataclasses import dataclass, field
from functools import cached_property
from pathlib import Path
from typing import Callable

import yaml

# Directions say which way a metric gets better. "info" metrics are reported
# but never gate a run.
LOWER = "lower"
HIGHER = "higher"
INFO = "info"

MAX_EXAMPLES = 5

CODE_EXTENSIONS = {
    ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py", ".rs", ".go", ".java",
    ".kt", ".kts", ".swift", ".rb", ".c", ".cc", ".cpp", ".h", ".hpp", ".cs",
    ".php", ".scala", ".sh", ".svelte", ".vue",
}


@dataclass
class Result:
    value: float
    examples: list[str] = field(default_factory=list)
    detail: dict | None = None


@dataclass
class Check:
    id: str
    description: str
    direction: str
    tolerance: float
    group: str
    fn: Callable[["Context"], Result]


REGISTRY: dict[str, Check] = {}


def check(id: str, description: str, direction: str = LOWER, tolerance: float = 0,
          group: str = "other"):
    """Register a check. `tolerance` is how far a metric may move the wrong way
    before `compare --fail-on-regression` fails."""
    if direction not in (LOWER, HIGHER, INFO):
        raise ValueError(f"bad direction {direction!r} for check {id}")

    def wrap(fn):
        if id in REGISTRY:
            raise ValueError(f"duplicate check id {id}")
        REGISTRY[id] = Check(id, description, direction, tolerance, group, fn)
        return fn

    return wrap


_LOADED: set[Path] = set()


def load_checks(checks_dir: Path) -> dict[str, Check]:
    checks_dir = checks_dir.resolve()
    if checks_dir in _LOADED:
        return REGISTRY
    _LOADED.add(checks_dir)
    for path in sorted(checks_dir.glob("*.py")):
        if path.name.startswith("_"):
            continue
        spec = importlib.util.spec_from_file_location(f"doctrack_eval_checks.{path.stem}", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    return REGISTRY


# ---------------------------------------------------------------------------
# Notes
# ---------------------------------------------------------------------------

FENCE_RE = re.compile(r"^(```|~~~).*?^\1[ \t]*$", re.MULTILINE | re.DOTALL)
INLINE_CODE_RE = re.compile(r"`[^`\n]+`")
WIKILINK_RE = re.compile(r"\[\[([^\]]+)\]\]")
MDLINK_RE = re.compile(r"(?<!!)\[([^\]]*)\]\([^)\s]*\)")
HEADING_RE = re.compile(r"^(#{1,6})\s+(.*)$", re.MULTILINE)


@dataclass
class Note:
    path: str  # relative to the vault, with .md
    frontmatter: dict
    body: str

    @property
    def stem(self) -> str:
        return Path(self.path).stem

    @property
    def key(self) -> str:
        return self.path[:-3] if self.path.endswith(".md") else self.path

    @property
    def type(self) -> str:
        t = self.frontmatter.get("type")
        if isinstance(t, str) and t:
            return t
        if self.path == "_project.md":
            return "index"
        return self.path.split("/")[0].rstrip("s")

    @property
    def generated(self) -> bool:
        """`generated: true`: a script or tool writes this note, so its prose
        is the generator's to fix and the writing checks skip it."""
        g = self.frontmatter.get("generated")
        return g is True or (isinstance(g, str) and g.strip().lower() in ("true", "yes"))

    @property
    def summary(self) -> str | None:
        s = self.frontmatter.get("summary")
        return s.strip() if isinstance(s, str) and s.strip() else None

    @cached_property
    def body_no_code(self) -> str:
        """Body with fenced blocks (code, Mermaid, Bases) removed."""
        return FENCE_RE.sub("", self.body)

    @cached_property
    def prose(self) -> str:
        """Body text a reader reads as sentences: no fences, inline code,
        headings, tables, HTML comments or wikilink targets."""
        text = re.sub(r"<!--.*?-->", "", self.body_no_code, flags=re.DOTALL)
        lines = []
        for line in text.splitlines():
            s = line.strip()
            if not s or s.startswith("#") or s.startswith("|"):
                continue
            lines.append(line)
        text = "\n".join(lines)
        text = INLINE_CODE_RE.sub("CODE", text)
        text = WIKILINK_RE.sub(lambda m: m.group(1).split("|")[-1], text)
        # A markdown link reads as its text; the address isn't prose.
        text = MDLINK_RE.sub(r"\1", text)
        return text

    def sections(self) -> dict[str, str]:
        """Map each heading's text (lowercased) to the text under it."""
        out: dict[str, str] = {}
        matches = list(HEADING_RE.finditer(self.body_no_code))
        for i, m in enumerate(matches):
            end = matches[i + 1].start() if i + 1 < len(matches) else len(self.body_no_code)
            out.setdefault(m.group(2).strip().lower(), self.body_no_code[m.end():end].strip())
        return out


def parse_note(text: str) -> tuple[dict, str]:
    if not text.startswith("---"):
        return {}, text
    m = re.match(r"^---\s*\n(.*?)\n---[ \t]*\n?", text, re.DOTALL)
    if not m:
        return {}, text
    try:
        fm = yaml.safe_load(m.group(1)) or {}
    except yaml.YAMLError:
        fm = {}
    if not isinstance(fm, dict):
        fm = {}
    return fm, text[m.end():]


def link_target(raw: str) -> str:
    """`[[a/b#h|Alias]]` -> `a/b`. In a table the alias pipe is escaped
    (`[[a/b\\|Alias]]`), and that backslash is not part of the target."""
    return raw.split("|")[0].removesuffix("\\").split("#")[0].strip()


def strip_link(value) -> str:
    """Turn a property value like '[[features/x|X]]' into 'features/x'."""
    s = str(value).strip()
    m = WIKILINK_RE.fullmatch(s)
    return link_target(m.group(1)) if m else s


SENTENCE_SPLIT_RE = re.compile(r"(?<=[.!?])\s+(?=[A-Z0-9\"'(\[`*])")


def sentences(text: str) -> list[str]:
    out = []
    for para in re.split(r"\n\s*\n", text):
        # A list item is its own unit; join wrapped lines inside it.
        for item in re.split(r"\n(?=\s*(?:[-*+]|\d+[.)])\s)", para):
            item = re.sub(r"^\s*(?:[-*+]|\d+[.)])\s+", "", item)
            item = " ".join(item.split())
            # Bold and italic markers sit between a full stop and the next
            # sentence ("**Done.** Next"), so drop them before splitting.
            item = re.sub(r"\*\*|__", "", item)
            if item:
                out.extend(s for s in SENTENCE_SPLIT_RE.split(item) if s)
    return out


# ---------------------------------------------------------------------------
# Context
# ---------------------------------------------------------------------------


class Context:
    """Everything a check may read. Expensive views are computed on first use."""

    def __init__(self, root: Path, vault: Path | None = None):
        self.root = root.resolve()
        self.vault = (vault or self.root / ".doctrack").resolve()
        self.notes: list[Note] = []
        for md in sorted(self.vault.rglob("*.md")):
            rel = md.relative_to(self.vault)
            if any(part.startswith(".") for part in rel.parts):
                continue
            fm, body = parse_note(md.read_text(encoding="utf-8", errors="replace"))
            self.notes.append(Note(rel.as_posix(), fm, body))

    # --- note lookup -------------------------------------------------------

    @cached_property
    def note_index(self) -> dict[str, Note]:
        """Resolve a wikilink target the way Obsidian does: by path, by file
        name, or by alias."""
        idx: dict[str, Note] = {}
        for n in self.notes:
            aliases = n.frontmatter.get("aliases") or []
            if isinstance(aliases, str):
                aliases = [aliases]
            for alias in aliases:
                idx.setdefault(str(alias).lower(), n)
        for n in self.notes:
            idx[n.stem.lower()] = n
        for n in self.notes:
            idx[n.key.lower()] = n
        return idx

    def resolve(self, target: str) -> Note | None:
        t = link_target(target).lower()
        if t.endswith(".md"):
            t = t[:-3]
        return self.note_index.get(t)

    @cached_property
    def vault_files(self) -> set[str]:
        return {p.relative_to(self.vault).as_posix() for p in self.vault.rglob("*") if p.is_file()}

    # --- source tree -------------------------------------------------------

    @cached_property
    def is_git(self) -> bool:
        return (self.root / ".git").exists()

    @cached_property
    def tracked_files(self) -> list[str]:
        """Files the project ships: `git ls-files` (tracked and staged) when the
        root is a repository, otherwise every file outside dot-directories."""
        if self.is_git:
            out = subprocess.run(["git", "-C", str(self.root), "ls-files", "-z"],
                                 capture_output=True, check=True).stdout
            files = [f for f in out.decode("utf-8", "replace").split("\0") if f]
        else:
            files = [p.relative_to(self.root).as_posix() for p in self.root.rglob("*")
                     if p.is_file() and not any(x.startswith(".") for x in p.relative_to(self.root).parts)]
        vault_rel = self.vault.relative_to(self.root).as_posix() if self.vault.is_relative_to(self.root) else None
        return sorted(f for f in files if not (vault_rel and f.startswith(vault_rel + "/")))

    @cached_property
    def tracked_set(self) -> set[str]:
        return set(self.tracked_files)

    @cached_property
    def code_files(self) -> list[str]:
        return [f for f in self.tracked_files if Path(f).suffix in CODE_EXTENSIONS]

    @cached_property
    def basename_index(self) -> dict[str, list[str]]:
        idx: dict[str, list[str]] = {}
        for f in self.tracked_files:
            idx.setdefault(Path(f).name, []).append(f)
        return idx

    def path_exists(self, ref: str) -> bool:
        ref = ref.strip().removeprefix("./")
        # Check the literal path first: Next.js routes like `app/[day]/route.ts`
        # contain glob characters but name a real file.
        if ref in self.tracked_set or (self.root / ref).exists():
            return True
        if any(c in ref for c in "*?["):
            return any(fnmatch.fnmatch(f, ref) for f in self.tracked_files)
        prefix = ref.rstrip("/") + "/"
        return any(f.startswith(prefix) for f in self.tracked_files)

    def ignored(self, paths: list[str]) -> set[str]:
        """Which of `paths` the project's .gitignore files exclude."""
        if not paths or not self.is_git:
            return set()
        proc = subprocess.run(["git", "-C", str(self.root), "check-ignore", "--no-index", "--stdin", "-z"],
                              input="\0".join(paths).encode(), capture_output=True)
        return {p for p in proc.stdout.decode("utf-8", "replace").split("\0") if p}

    @cached_property
    def source_identifiers(self) -> set[str]:
        """Every identifier-shaped token in tracked text files."""
        tokens: set[str] = set()
        word = re.compile(r"[A-Za-z_$][A-Za-z0-9_$]*")
        for f in self.tracked_files:
            p = self.root / f
            try:
                if p.stat().st_size > 2_000_000:
                    continue
                data = p.read_bytes()
            except OSError:
                continue
            if b"\0" in data[:4096]:
                continue
            tokens.update(word.findall(data.decode("utf-8", "replace")))
        return tokens

    # --- vault structure ---------------------------------------------------

    @cached_property
    def registry_rows(self) -> list[dict]:
        """Rows of every File Registry table in the vault (a table whose header
        has a 'Source File' column)."""
        rows = []
        for n in self.notes:
            lines = n.body_no_code.splitlines()
            i = 0
            while i < len(lines):
                cells = _cells(lines[i])
                if cells and any(c.lower() in ("source file", "file") for c in cells) and i + 1 < len(lines) \
                        and re.match(r"^\s*\|?\s*:?-{3,}", lines[i + 1]):
                    header = [c.lower() for c in cells]
                    i += 2
                    while i < len(lines) and lines[i].strip().startswith("|"):
                        values = _cells(lines[i])
                        row = dict(zip(header, values))
                        row["_note"] = n.path
                        rows.append(row)
                        i += 1
                    continue
                i += 1
        return rows

    def file_refs(self) -> list[tuple[Note, str, str]]:
        """(note, ref, where) for every file path a note claims: frontmatter
        `files:`, File Registry rows, and path-shaped inline code in the body."""
        out = []
        for n in self.notes:
            files = n.frontmatter.get("files") or []
            if isinstance(files, str):
                files = [files]
            for f in files:
                out.append((n, str(f).strip(), "files"))
            for span in re.findall(r"`([^`\n]+)`", n.body_no_code):
                if is_path_ref(span.strip()):
                    out.append((n, span.strip(), "body"))
        for row in self.registry_rows:
            src = row.get("source file") or row.get("file")
            if src:
                note = next(n for n in self.notes if n.path == row["_note"])
                out.append((note, strip_link(src).strip("` "), "registry"))
        return out


# A relative path with a directory part and a file extension, e.g.
# `lib/db/index.ts` or `docs/*.md`. URLs, flags and absolute paths don't match.
PATH_RE = re.compile(r"(?![a-z]+://)[\w.@\-*\[\]]+(?:/[\w.@\-*\[\]]+)+\.[A-Za-z0-9]{1,8}")


def is_path_ref(span: str) -> bool:
    """True for a span that names a project file. Package imports
    (`@scope/pkg/x.css`) and version strings (`gcc-15.1.0`) don't count."""
    if not PATH_RE.fullmatch(span) or span.startswith("@"):
        return False
    return not span.rsplit(".", 1)[-1].isdigit()


def _cells(line: str) -> list[str] | None:
    s = line.strip()
    if not s.startswith("|"):
        return None
    return [c.strip() for c in s.strip("|").split("|")]


def examples(items) -> list[str]:
    items = list(items)
    return items[:MAX_EXAMPLES]
