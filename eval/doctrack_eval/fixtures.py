"""Pinned fixture projects: fetched once per commit, copied fresh for each run."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

EVAL_DIR = Path(__file__).resolve().parent.parent


def load_specs() -> dict:
    return json.loads((EVAL_DIR / "fixtures.json").read_text())


def cache_dir() -> Path:
    base = os.environ.get("DOCTRACK_EVAL_CACHE") or os.path.join(
        os.environ.get("XDG_CACHE_HOME") or os.path.expanduser("~/.cache"), "doctrack-eval")
    return Path(base)


def _git(*args, cwd=None, **kw):
    return subprocess.run(["git", *args], cwd=cwd, check=True, **kw)


def fetch(name: str, spec: dict) -> Path:
    """Return a bare repository that holds the fixture's pinned commit."""
    repo = cache_dir() / f"{name}.git"
    if not repo.exists():
        repo.parent.mkdir(parents=True, exist_ok=True)
        _git("init", "--bare", "-q", str(repo))
    have = subprocess.run(["git", "--git-dir", str(repo), "cat-file", "-e", spec["commit"] + "^{commit}"],
                          capture_output=True).returncode == 0
    if not have:
        env = dict(os.environ, GIT_LFS_SKIP_SMUDGE="1", GIT_TERMINAL_PROMPT="0")
        _git("--git-dir", str(repo), "fetch", "--depth", "1", "-q", spec["repo"], spec["commit"], env=env)
    return repo


def materialize(name: str, spec: dict | None = None, source: Path | None = None) -> Path:
    """Write a fresh working copy of the fixture to a temp directory and make it
    a one-commit git repository, so doctrack and the checks see a normal
    checkout. `source` copies a local directory instead of fetching."""
    work = Path(tempfile.mkdtemp(prefix=f"doctrack-eval-{name}-"))
    if source is not None:
        shutil.copytree(source, work, dirs_exist_ok=True, ignore=shutil.ignore_patterns(".git"))
    else:
        repo = fetch(name, spec)
        archive = subprocess.Popen(["git", "--git-dir", str(repo), "archive", spec["commit"]],
                                   stdout=subprocess.PIPE)
        subprocess.run(["tar", "-x", "-C", str(work)], stdin=archive.stdout, check=True)
        archive.stdout.close()
        if archive.wait() != 0:
            raise RuntimeError(f"git archive failed for fixture {name}")
    env = dict(os.environ, GIT_AUTHOR_NAME="doctrack-eval", GIT_AUTHOR_EMAIL="eval@doctrack.invalid",
               GIT_COMMITTER_NAME="doctrack-eval", GIT_COMMITTER_EMAIL="eval@doctrack.invalid",
               GIT_AUTHOR_DATE="2026-01-01T00:00:00Z", GIT_COMMITTER_DATE="2026-01-01T00:00:00Z")
    _git("init", "-q", "-b", "main", cwd=work)
    _git("add", "-A", cwd=work)
    _git("-c", "commit.gpgsign=false", "commit", "-q", "-m", f"fixture {name}", cwd=work, env=env)
    return work
