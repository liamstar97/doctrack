---
type: reference
original_path: README.md
files:
  - README.md
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "README Reference"
---
# README Reference

Imported reference summary of `README.md` (updated for v4.0.0 CLI-first, harness-agnostic workflow).

## Overview

`README.md` documents Doctrack's capabilities, installation, CLI subcommands, and vault layout:

- **One-command installation**: `npx github:liamstar97/doctrack` (`scripts/install.mjs`), `install.sh`, and `install.ps1` install prebuilt `doctrack` and `doctrack-lsp` binaries plus `.agents/skills/doctrack/` (with a `.claude/skills/doctrack` link for Claude Code) via `doctrack install-skill` (plus `npx skills add liamstar97/doctrack` and `cargo binstall` alternatives).
- **CLI & LSP binaries**: `doctrack` (`crates/dt-cli`) for coverage (with migration, release-update, and skill-drift notices; opt out via `DOCTRACK_NO_UPDATE_CHECK=1`), validation (`validate`), impact analysis (`impact`), symbol resolution (`resolve`), `refresh`, full-body `search`, backlink-safe `mv`/`backlinks`, multi-harness `setup-hooks` (including `pre-merge-commit` + `.doctrack/.gitattributes`), v2/v3 → v4 `migrate` (`--check`, `--harness-only`, `--vault-only`), semantic `merge-driver`, embedded `install-skill`, `cache`, and GitHub Release `update` (`--check`); plus optional `doctrack-lsp` (`crates/dt-lsp`) for editor hover, go-to-definition, and live diagnostics.
- **Knowledge graph & caching**: Standard Obsidian vault in `.doctrack/` paired with atomic `.doctrack/.cache/` (`symbols-v1.json`) mtime/size symbol caching.
- **Instructions**: Uses canonical `AGENTS.md` with a 1-line `@AGENTS.md` `CLAUDE.md` compatibility shim.

## Related notes

- [[features/doctrack-skill|doctrack-skill]]
- [[features/dt-cli|dt-cli]]
- [[features/dt-lsp|dt-lsp]]
- [[concepts/two-half-architecture|Two-Half Architecture]]
- [[references/contributing|Contributing Guide]]
