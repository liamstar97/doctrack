---
project: doctrack
type: index
doctrack_version: "3.0.0"
monorepo: false
initialized: "2026-12-01"
last_updated: "2026-12-01"
files:
  - CLAUDE.md
  - ./Cargo.toml
  - .github/workflows/ci.yml
tags:
  - doctrack/type/index
  - doctrack/status/active
  - doctrack/audience/claude
---
# Doctrack

Doctrack maintains a persistent codebase knowledge graph in a local Obsidian vault (`.doctrack/`) paired with a Rust bidirectional code↔documentation indexer (`dt-index`, `dt-watch`, `dt-mcp`, `dt-lsp`), a Claude Code skill (`skills/doctrack/SKILL.md`), and a Python vault evaluator (`scripts/evaluate_vault.py`).

## Architecture Overview

```mermaid
flowchart TD
    Skill[doctrack-skill] -->|guides Claude| MCP[dt-mcp]
    MCP -->|uses| Index[dt-index]
    LSP[dt-lsp] -->|uses| Index
    Watch[dt-watch] -->|reindexes| Index
    MCP -->|starts| Watch
    LSP -->|starts| Watch
    Eval[vault-evaluator] -->|scores|.doctrack
    class Skill,MCP,Index,LSP,Watch,Eval internal-link;
```

## Init Progress

Current phase: **complete**

## Features

| Feature | Note | Description | Status |
|---------|------|-------------|--------|
| dt-index | [[features/dt-index|dt-index]] | Tree-sitter symbol extraction, vault note parsing, 3-tier linking | active |
| dt-watch | [[features/dt-watch|dt-watch]] | Debounced filesystem watcher driving incremental index updates | active |
| dt-mcp | [[features/dt-mcp|dt-mcp]] | MCP stdio server (8 tools), CLI checks, and Claude Code hook setup | active |
| dt-lsp | [[features/dt-lsp|dt-lsp]] | tower-lsp editor server for hover, go-to-definition, diagnostics | active |
| doctrack-skill | [[features/doctrack-skill|doctrack-skill]] | Knowledge graph schema, tag taxonomy, init and refresh workflows | active |
| vault-evaluator | [[features/vault-evaluator|vault-evaluator]] | Benchmark scorer for vault coverage, density, tags, and Mermaid | active |

## Cross-Cutting Knowledge

- **Concepts**: [[concepts/two-half-architecture|Two-Half Architecture]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]]
- **Decisions**: [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]], [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]], [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]], [[decisions/delegated-vault-io-to-mcpvault|Delegated Vault I/O to mcpvault]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]], [[interfaces/mcp-tool-surface|MCP Tool Surface]], [[interfaces/lsp-protocol-surface|LSP Protocol Surface]]
- **Guides**: [[guides/development|Development Guide]], [[guides/benchmarking|Benchmarking Guide]]
- **References**: [[references/readme|README]], [[references/contributing|Contributing Guide]], [[references/analysis-backlog|Repository Analysis & Open Backlog]]

## File Registry

| Source File | Feature | Component |
|-------------|---------|-----------|
| `crates/dt-index/src/lib.rs` | dt-index | [[components/dt-index/index-store|Index Store]] |
| `crates/dt-index/src/index.rs` | dt-index | [[components/dt-index/index-store|Index Store]] |
| `crates/dt-index/src/vault.rs` | dt-index | [[components/dt-index/vault-parser|Vault Parser]] |
| `crates/dt-index/src/symbols.rs` | dt-index | [[components/dt-index/symbol-extractor|Symbol Extractor]] |
| `crates/dt-index/src/matching.rs` | dt-index | [[components/dt-index/doc-matcher|Doc Matcher]] |
| `crates/dt-index/tests/index_integration.rs` | dt-index | [[components/dt-index/index-integration-tests|Index Integration Tests]] |
| `crates/dt-watch/src/lib.rs` | dt-watch | [[components/dt-watch/debounced-watcher|Debounced Watcher]] |
| `crates/dt-watch/src/watcher.rs` | dt-watch | [[components/dt-watch/debounced-watcher|Debounced Watcher]] |
| `crates/dt-mcp/build.rs` | dt-mcp | [[components/dt-mcp/cli-and-hooks|CLI and Hooks]] |
| `crates/dt-mcp/src/main.rs` | dt-mcp | [[components/dt-mcp/cli-and-hooks|CLI and Hooks]] |
| `crates/dt-mcp/src/tools.rs` | dt-mcp | [[components/dt-mcp/mcp-tools|MCP Tools]] |
| `crates/dt-lsp/build.rs` | dt-lsp | [[components/dt-lsp/lsp-server|LSP Server]] |
| `crates/dt-lsp/src/main.rs` | dt-lsp | [[components/dt-lsp/lsp-server|LSP Server]] |
| `crates/dt-lsp/src/server.rs` | dt-lsp | [[components/dt-lsp/lsp-server|LSP Server]] |
| `crates/dt-lsp/src/capabilities.rs` | dt-lsp | [[components/dt-lsp/lsp-server|LSP Server]] |
| `crates/dt-lsp/src/hover.rs` | dt-lsp | [[components/dt-lsp/hover-and-definition|Hover and Definition]] |
| `crates/dt-lsp/src/definition.rs` | dt-lsp | [[components/dt-lsp/hover-and-definition|Hover and Definition]] |
| `crates/dt-lsp/src/diagnostics.rs` | dt-lsp | [[components/dt-lsp/vault-diagnostics|Vault Diagnostics]] |
| `scripts/evaluate_vault.py` | vault-evaluator | [[features/vault-evaluator|vault-evaluator]] |
| `skills/doctrack/SKILL.md` | doctrack-skill | [[features/doctrack-skill|doctrack-skill]] |

## Core Symbol Map

- **Matching (`dt-index`)**: `link_all`, `link_note`, `best_fuzzy_file`, `FUZZY_SCORE_THRESHOLD`, `MAX_STRONG_FANOUT`, `MIN_IDENT_LEN`.
- **Watcher (`dt-watch`)**: `FileWatcher::new`, `FileWatcher::start`, `WatchEvent`, `is_markdown`.
- **MCP CLI (`dt-mcp`)**: `require_arg`, `project_root`, `run_check_impact`, `run_validate_note`, `run_coverage`, `print_version`, `print_help`, `run_update`, `setup_hooks`.
- **LSP Server (`dt-lsp`)**: `run_check`, `DoctrackServer` (`new`, `LanguageServer` trait: `initialize`, `initialized`, `shutdown`, `goto_definition`, `did_open`, `did_save`), `run_watcher`, `server_capabilities`, `handle_hover`, `handle_goto_definition`, `check_note`.
