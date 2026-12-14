---
project: doctrack
type: index
doctrack_version: "4.1.0"
monorepo: false
initialized: "2026-12-01"
last_updated: "2026-12-14"
files:
  - AGENTS.md
  - CLAUDE.md
  - ./Cargo.toml
  - ./package.json
  - install.sh
  - install.ps1
  - .github/workflows/ci.yml
  - .github/workflows/release.yml
tags:
  - doctrack/type/index
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Doctrack"
---
# Doctrack

Doctrack maintains a persistent codebase knowledge graph in a local Obsidian vault (`.doctrack/`) paired with a Rust bidirectional code↔documentation indexer (`dt-index`, `dt-watch`, `dt-cli` → `doctrack`, `dt-lsp` → `doctrack-lsp`), an [Agent Skills](https://agentskills.io)-compliant skill (`skills/doctrack/SKILL.md`), and a Python vault evaluator (`scripts/evaluate_vault.py`).

## Architecture Overview

```mermaid
flowchart TD
    Skill[doctrack-skill] -->|invokes CLI| CLI[dt-cli]
    CLI -->|uses| Index[dt-index]
    LSP[dt-lsp] -->|uses| Index
    Watch[dt-watch] -->|reindexes| Index
    LSP -->|starts| Watch
    Eval[vault-evaluator] -->|scores|.doctrack
    Ext[editor-extensions] -->|starts| LSP
    class Skill,CLI,Index,LSP,Watch,Eval,Ext internal-link;
```

## Init Progress

Current phase: **complete**

## Features

| Feature | Note | Description | Status |
|---------|------|-------------|--------|
| dt-index | [[features/dt-index\|dt-index]] | Tree-sitter symbol extraction, vault parsing, 3-tier linking, cache, validation | active |
| dt-watch | [[features/dt-watch\|dt-watch]] | Debounced filesystem watcher driving incremental index updates | active |
| dt-cli | [[features/dt-cli\|dt-cli]] | CLI-first `doctrack` binary: queries, `mv`, `setup-hooks`, and `migrate` | active |
| dt-lsp | [[features/dt-lsp\|dt-lsp]] | tower-lsp editor server for hover, definition, references, code lens, links, note search, diagnostics | active |
| doctrack-skill | [[features/doctrack-skill\|doctrack-skill]] | Harness-agnostic skill (`SKILL.md` + `references/`) for init and refresh | active |
| vault-evaluator | [[features/vault-evaluator\|vault-evaluator]] | Benchmark scorer for vault coverage, density, tags, and Mermaid | active |
| vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] | Runs a doctrack binary on a pinned project and fails CI when a vault score gets worse | active |
| editor-extensions | [[features/editor-extensions\|editor-extensions]] | VS Code and Zed extensions that start doctrack-lsp, not published yet | active |

## Views

![[_views.base#Components by feature]]

## Cross-Cutting Knowledge

- **Concepts**: [[concepts/two-half-architecture|Two-Half Architecture]], [[concepts/tiered-confidence-matching|Tiered Confidence Matching]], [[concepts/incremental-reindexing|Incremental Reindexing]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]]
- **Decisions**: [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]], [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]], [[decisions/adopted-agents-md-and-agent-skills-standard|Adopted AGENTS.md and Agent Skills Standard]], [[decisions/chose-tree-sitter-and-dashmap|Chose Tree-sitter and DashMap]], [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]], [[decisions/guarded-hooks-and-opt-in-session-installer|Guarded Hooks and Opt-In Session Installer]], [[decisions/delegated-vault-io-to-mcpvault|Delegated Vault I/O to mcpvault (Superseded)]]
- **Interfaces**: [[interfaces/dt-index-api|dt-index API]], [[interfaces/cli-surface|CLI Surface]], [[interfaces/lsp-protocol-surface|LSP Protocol Surface]]
- **Guides**: [[guides/development|Development Guide]], [[guides/benchmarking|Benchmarking Guide]]
- **References**: [[references/readme|README]], [[references/contributing|Contributing Guide]], [[references/analysis-backlog|Repository Analysis & Open Backlog]]

## File Registry

| Source File | Feature | Component |
|-------------|---------|-----------|
| `crates/dt-index/src/lib.rs` | dt-index | [[components/dt-index/index-store\|Index Store]] |
| `crates/dt-index/src/index.rs` | dt-index | [[components/dt-index/index-store\|Index Store]] |
| `crates/dt-index/src/gitignore.rs` | dt-index | [[components/dt-index/index-store\|Index Store]] |
| `crates/dt-index/src/cache.rs` | dt-index | [[components/dt-index/symbol-cache\|Symbol Cache]] |
| `crates/dt-index/src/validate.rs` | dt-index | [[components/dt-index/vault-validator\|Vault Validator]] |
| `crates/dt-index/src/vault.rs` | dt-index | [[components/dt-index/vault-parser\|Vault Parser]] |
| `crates/dt-index/src/symbols.rs` | dt-index | [[components/dt-index/symbol-extractor\|Symbol Extractor]] |
| `crates/dt-index/src/matching.rs` | dt-index | [[components/dt-index/doc-matcher\|Doc Matcher]] |
| `crates/dt-index/src/shape.rs` | dt-index | [[components/dt-index/note-shape-checks\|Note Shape Checks]] |
| `crates/dt-index/src/refs.rs` | dt-index | [[components/dt-index/code-navigation\|Code Navigation]] |
| `crates/dt-index/src/nav.rs` | dt-index | [[components/dt-index/code-navigation\|Code Navigation]] |
| `crates/dt-index/src/conflict.rs` | dt-index | [[components/dt-index/conflict-blocks\|Conflict Blocks and Ledger]] |
| `crates/dt-index/src/facts.rs` | dt-index | [[components/dt-index/conflict-blocks\|Conflict Blocks and Ledger]] |
| `crates/dt-index/src/vault_location.rs` | dt-index | [[components/dt-index/vault-location\|Vault Location]] |
| `crates/dt-index/tests/index_integration.rs` | dt-index | [[components/dt-index/index-integration-tests\|Index Integration Tests]] |
| `crates/dt-watch/src/lib.rs` | dt-watch | [[components/dt-watch/debounced-watcher\|Debounced Watcher]] |
| `crates/dt-watch/src/watcher.rs` | dt-watch | [[components/dt-watch/debounced-watcher\|Debounced Watcher]] |
| `crates/dt-cli/build.rs` | dt-cli | [[components/dt-cli/cli-entrypoint\|CLI Entrypoint]] |
| `crates/dt-cli/src/lib.rs` | dt-cli | [[components/dt-cli/cli-entrypoint\|CLI Entrypoint]] |
| `crates/dt-cli/src/main.rs` | dt-cli | [[components/dt-cli/cli-entrypoint\|CLI Entrypoint]] |
| `crates/dt-cli/src/commands.rs` | dt-cli | [[components/dt-cli/commands\|CLI Commands]] |
| `crates/dt-cli/src/install_skill.rs` | dt-cli | [[components/dt-cli/install-skill\|Skill Installer and Release Distribution]] |
| `crates/dt-cli/src/merge_driver.rs` | dt-cli | [[components/dt-cli/merge-driver\|Semantic Vault Merge Driver]] |
| `crates/dt-cli/src/resolve.rs` | dt-cli | [[components/dt-cli/resolve-conflicts\|Resolve Conflicts]] |
| `crates/dt-cli/tests/resolve_conflicts.rs` | dt-cli | [[components/dt-cli/resolve-conflicts\|Resolve Conflicts]] |
| `crates/dt-cli/tests/common/mod.rs` | dt-cli | [[components/dt-cli/resolve-conflicts\|Resolve Conflicts]] |
| `crates/dt-cli/src/mode.rs` | dt-cli | [[components/dt-cli/vault-modes\|Vault Modes]] |
| `crates/dt-cli/tests/vault_modes.rs` | dt-cli | [[components/dt-cli/vault-modes\|Vault Modes]] |
| `crates/dt-cli/src/reconcile.rs` | dt-cli | [[components/dt-cli/reconcile\|Reconcile]] |
| `crates/dt-cli/tests/reconcile.rs` | dt-cli | [[components/dt-cli/reconcile\|Reconcile]] |
| `crates/dt-cli/src/reconcile_pass.rs` | dt-cli | [[components/dt-cli/reconcile-pass\|Reconcile Pass]] |
| `crates/dt-cli/tests/reconcile_pass.rs` | dt-cli | [[components/dt-cli/reconcile-pass\|Reconcile Pass]] |
| `crates/dt-cli/src/nav.rs` | dt-cli | [[components/dt-cli/nav-command\|Nav Command]] |
| `crates/dt-cli/tests/nav.rs` | dt-cli | [[components/dt-cli/nav-command\|Nav Command]] |
| `crates/dt-cli/src/mv.rs` | dt-cli | [[components/dt-cli/note-mover\|Note Mover]] |
| `crates/dt-cli/src/obsidian.rs` | dt-cli | [[components/dt-cli/obsidian-browsing\|Obsidian Browsing]] |
| `crates/dt-cli/src/hooks.rs` | dt-cli | [[components/dt-cli/hooks-and-migrate\|Hooks and Migrate]] |
| `crates/dt-cli/src/migrate.rs` | dt-cli | [[components/dt-cli/hooks-and-migrate\|Hooks and Migrate]] |
| `crates/dt-cli/src/properties.rs` | dt-cli | [[components/dt-cli/hooks-and-migrate\|Hooks and Migrate]] |
| `crates/dt-cli/src/update_check.rs` | dt-cli | [[components/dt-cli/update-check\|Release Update Checker and Skill Drift Detection]] |
| `crates/dt-cli/tests/cli_integration.rs` | dt-cli | [[components/dt-cli/hooks-and-migrate\|Hooks and Migrate]] |
| `crates/dt-lsp/build.rs` | dt-lsp | [[components/dt-lsp/lsp-server\|LSP Server]] |
| `crates/dt-lsp/src/main.rs` | dt-lsp | [[components/dt-lsp/lsp-server\|LSP Server]] |
| `crates/dt-lsp/src/server.rs` | dt-lsp | [[components/dt-lsp/lsp-server\|LSP Server]] |
| `crates/dt-lsp/src/capabilities.rs` | dt-lsp | [[components/dt-lsp/lsp-server\|LSP Server]] |
| `crates/dt-lsp/src/hover.rs` | dt-lsp | [[components/dt-lsp/hover-and-definition\|Hover and Definition]] |
| `crates/dt-lsp/src/definition.rs` | dt-lsp | [[components/dt-lsp/hover-and-definition\|Hover and Definition]] |
| `crates/dt-lsp/src/diagnostics.rs` | dt-lsp | [[components/dt-lsp/vault-diagnostics\|Vault Diagnostics]] |
| `crates/dt-lsp/src/nav.rs` | dt-lsp | [[components/dt-lsp/editor-navigation\|Editor Navigation]] |
| `crates/dt-lsp/src/lens.rs` | dt-lsp | [[components/dt-lsp/editor-navigation\|Editor Navigation]] |
| `crates/dt-lsp/src/references.rs` | dt-lsp | [[components/dt-lsp/editor-navigation\|Editor Navigation]] |
| `crates/dt-lsp/src/links.rs` | dt-lsp | [[components/dt-lsp/editor-navigation\|Editor Navigation]] |
| `crates/dt-lsp/src/symbols.rs` | dt-lsp | [[components/dt-lsp/editor-navigation\|Editor Navigation]] |
| `crates/dt-lsp/src/commands.rs` | dt-lsp | [[components/dt-lsp/editor-navigation\|Editor Navigation]] |
| `crates/dt-lsp/src/test_support.rs` | dt-lsp | [[components/dt-lsp/lsp-tests\|LSP Tests]] |
| `crates/dt-lsp/tests/protocol.rs` | dt-lsp | [[components/dt-lsp/lsp-tests\|LSP Tests]] |
| `editors/vscode/src/extension.ts` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/vscode/src/test/fixture.ts` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/vscode/src/test/runTests.ts` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/vscode/src/test/suite/index.ts` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/vscode/src/test/suite/extension.test.ts` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/vscode/package.json` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/zed/src/lib.rs` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `editors/zed/extension.toml` | editor-extensions | [[features/editor-extensions\|editor-extensions]] |
| `scripts/evaluate_vault.py` | vault-evaluator | [[features/vault-evaluator\|vault-evaluator]] |
| `eval/run.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/doctrack_eval/cli.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/doctrack_eval/core.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/doctrack_eval/fixtures.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/checks/summaries.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/checks/file_refs.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/checks/structure.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/checks/coverage.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/checks/code_names.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/checks/writing.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/tests/test_checks.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/doctrack_eval/agent_eval.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/doctrack_eval/agent_cases.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/agent/scripted_agent.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/tests/test_agent_eval.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/doctrack_eval/seeded.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/agent/scripted_reconcile_agent.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `eval/tests/test_seeded.py` | vault-regression-eval | [[features/vault-regression-eval\|vault-regression-eval]] |
| `skills/doctrack/SKILL.md` | doctrack-skill | [[features/doctrack-skill\|doctrack-skill]] |

## Core Symbol Map

| Area | Crate | Key symbols |
| --- | --- | --- |
| Index & Cache | `dt-index` | `Index` (`flush_symbol_cache`), `WikilinkResolution`, `SymbolCache` (`Default::default`, `load`, `get`, `save`, `inspect`, `clear`), `CacheStatus`, `CacheClearResult`, `cache_dir`, `cache_file_path`, `CachedFile`, `CACHE_SCHEMA_VERSION`, `CACHE_DIR_NAME`, `CACHE_FILE_NAME`, `file_stamp`, `validate_note`, `validate_vault`, `IssueSeverity`, `IssueKind`, `ValidationIssue`, `NoteValidation` (`has_errors`, `has_issues`), `check_tags`, `check_mermaid`, `contains_hex_color`. |
| Matching | `dt-index` | `link_all`, `link_note`, `best_fuzzy_file`, `FUZZY_SCORE_THRESHOLD`, `MAX_STRONG_FANOUT`, `MIN_IDENT_LEN`. |
| Watcher | `dt-watch` | `FileWatcher::new`, `FileWatcher::start`, `WatchEvent`, `is_markdown`. |
| CLI | `dt-cli` | `default_project_root`, `version_string`, `emit`, `require_single_arg`, `reject_extra_args`, `fail_usage`, `print_help`, `coverage`, `validate`, `impact`, `docs_for_file`, `resolve_symbol`, `stale`, `refresh`, `search`, `backlinks`, `cache_status`, `cache_clear`, `CacheStatusReport`, `CacheClearReport`, `format_cache_status`, `format_cache_clear`, `run_update`, `UpdateOptions`, `print_post_update_next_steps`, `install_skill`, `InstallSkillOptions`, `InstallSkillReport`, `EmbeddedSkillFile`, `EMBEDDED_SKILL_FILES`, `resolve_home_dir`, `format_install_skill`, `ensure_claude_link`, `ClaudeLinkReport`, `CLAUDE_LINK_TARGET`, `format_claude_link`, `move_note`, `MoveReport`, `UpdatedBacklinkFile`, `format_move`, `replace_wikilink_target`, `rewrite_wikilinks_in_markdown`, `setup_hooks`, `HookTarget`, `session_start_script_body`, `migrate`, `MigrateScope`, `InstructionCase`, `MigrateOptions`, `check_migration_notices`, `run_merge_driver`, `merge_note`, `MergeOutcome`, `UpdateCheckCache`, `UpdateNotice`, `UpdateCheckReport`, `SkillDriftNotice`, `check_for_update_cached`, `check_for_update_now`, `format_update_check`, `check_skill_version_drift`, `record_installed_version`. |
| LSP Server | `dt-lsp` | `run_check`, `DoctrackServer` (`new`, `LanguageServer` trait: `initialize`, `initialized`, `shutdown`, `goto_definition`, `references`, `code_lens`, `document_link`, `symbol`, `execute_command`, `did_open`, `did_save`), `run_plan`, `run_watcher`, `server_capabilities`, `handle_hover`, `handle_goto_definition`, `check_note`, `handle_code_lens`, `handle_references`, `handle_document_link`, `handle_workspace_symbol`, `plan_open_notes`, `plan_open_in_obsidian`. |
