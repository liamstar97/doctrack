---
type: reference
original_path: README.md
files:
  - README.md
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/agent
---
# README Reference

Imported reference summary of `README.md` (updated for v4.0.0 CLI-first, harness-agnostic workflow).

## Overview

`README.md` documents Doctrack's capabilities, installation, CLI subcommands, and vault layout:

- **Skill installation**: `npx skills add liamstar97/doctrack` into `.agents/skills/` (or `-g` globally), following the open [Agent Skills](https://agentskills.io) standard.
- **CLI & LSP binaries**: `doctrack` (`crates/dt-cli`) for coverage, validation (`validate`), impact analysis (`impact`), symbol resolution (`resolve`), `refresh`, full-body `search`, backlink-safe `mv`/`backlinks`, multi-harness `setup-hooks`, and v2/v3 → v4 `migrate`; plus optional `doctrack-lsp` (`crates/dt-lsp`) for editor hover, go-to-definition, and live diagnostics.
- **Knowledge graph & caching**: Standard Obsidian vault in `.doctrack/` paired with atomic `.doctrack/.cache/` (`symbols-v1.json`) mtime/size symbol caching.
- **Instructions**: Uses canonical `AGENTS.md` with a 1-line `@AGENTS.md` `CLAUDE.md` compatibility shim.

## Related notes

- [[features/doctrack-skill|doctrack-skill]]
- [[features/dt-cli|dt-cli]]
- [[features/dt-lsp|dt-lsp]]
- [[concepts/two-half-architecture|Two-Half Architecture]]
- [[references/contributing|Contributing Guide]]
