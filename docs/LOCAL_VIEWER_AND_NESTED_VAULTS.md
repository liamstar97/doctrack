# Doctrack Local Web Viewer (`dt-ui`) & Nested Vaults

*Design spec agreed 2026-12-16 for [#30](https://github.com/Imminent-Latency/doctrack/issues/30) and [#31](https://github.com/Imminent-Latency/doctrack/issues/31).*

## Sequencing

- **Phase 1 (#30 — Local Web Viewer):** Ship `crates/dt-ui` for single-vault projects with clean multi-vault URL and state extension points, embedded in both `doctrack ui` and `doctrack-lsp`, plus a native VS Code Webview side panel.
- **Phase 2 (#31 — Nested Vaults):** Add one-way parent→child nested `.doctrack/` vaults, nearest-vault CLI/LSP routing, lazy child code indexing, and the `dt-ui` vault switcher and projected parent back-context.

---

## Phase 1: Built-In Local Web Viewer (`dt-ui`, #30)

### 1. Crate & Server Lifecycle
- New workspace crate: `crates/dt-ui` (`dt-index ← dt-watch ← dt-ui`), consumed by both `dt-cli` (`doctrack ui`) and `dt-lsp` (`doctrack-lsp`).
- **`doctrack-lsp` runtime:** Spawns an HTTP listener bound strictly to `127.0.0.1:0` (ephemeral port per workspace) tied to the `doctrack-lsp` process lifetime. Starts lazily (or on `initialized` only when a vault exists) so workspaces without a vault open zero ports, and exits cleanly when the editor shuts down the LSP.
- **`doctrack ui` runtime:** Standalone CLI subcommand (`doctrack ui [--port <N>] [--no-open]`) hosting the exact same `dt-ui` router backed by `Arc<ArcSwap<Index>>` and `dt-watch` live reload.

### 2. Editor Integration & Round-Trip Links
- **LSP hover format (`crates/dt-lsp/src/hover.rs`):**
  - Primary clickable note title opens the rendered local viewer (`http://127.0.0.1:<port>/note/<vault-rel-path>#L<1-based-line>`).
  - Secondary `[Source]` link opens the raw file directly (`file:///...#L<n>`).
  - Replaces `obsidian://` hover links and `doctrack.openInObsidian` with `dt-ui` and `doctrack.openViewer`.
- **VS Code / Cursor / Antigravity / Windsurf (`editors/vscode`):**
  - Intercepts viewer links, CodeLens note opens, and status bar clicks to open/update a native **VS Code Webview side panel** displaying the rendered note alongside code (never leaving the editor).
- **Zed / Neovim / Helix:**
  - Clicking the hover note title opens the localhost URL in the browser with rendered Markdown, Mermaid, callouts, and `#L` scroll/highlight.
- **Return links back to editor:**
  - Every resolved code ref and the "Edit in editor" button emit editor deep links (`zed://file/<abs>:<line>`, `vscode://file/<abs>:<line>`, `cursor://file/<abs>:<line>`).
  - Auto-detected from LSP `initialize.clientInfo.name` (defaulting sensibly in standalone `doctrack ui`) with a persistent UI toggle to override.

### 3. Phase 1 (v1) Feature Surface
Full browsing parity with Obsidian, powered live by `dt-index` and `dt-watch`:
- **Rendered Note View:**
  - Markdown rendering, syntax-highlighted fenced code blocks, Obsidian-style callouts (`> [!abstract]`, `> [!info]-`, `> [!warning]`, etc.), and offline Mermaid diagram rendering.
  - Clickable `[[wikilinks]]` resolved through `dt-index`.
  - Live inline code-ref badges (`` `symbol` in `path` ``) showing `dt-index` resolution status (`Resolved`, `Moved`, `Stale`, `Ambiguous`) and jumping directly to the code location in the editor.
  - Compact frontmatter property bar (`type`, `status`, `tags`, `feature`, `depends_on`, `used_by`, `implements`, `files`).
  - Backlinks list, `#L<n>` target line highlighting/scrolling, "Edit in editor" button, and live reload over SSE/WebSocket when `dt-watch` reindexes.
- **Navigation & Search:**
  - Collapsible sidebar grouped by note type/folder with type color indicators.
  - Instant `Cmd+K` fuzzy search across note titles, aliases, summaries, body lines, and code symbols (`nucleo-matcher` via `dt-index`).
- **Interactive Architecture Map:**
  - Extract shared dependency-layering and edge-selection logic (`layout_layered_rows`, `pair_dependencies`, `strongest_edges`, `TYPE_COLORS`) out of `crates/dt-cli/src/obsidian.rs` into a shared layout module.
  - Render an interactive SVG map (feature dependency layers + drill-down per-feature component maps + cross-cutting directory) with pan/zoom and click-to-open.
- **Deferred to v1.1:**
  - Health / Coverage / Staleness dashboard view.
  - `doctrack export` static HTML site generator for PR previews / GitHub Pages.

### 4. Frontend Stack & Packaging (Pure-Rust Build)
- `cargo install --git` and release CI workflows must remain **pure Rust** with zero Node.js build step.
- **Rust-side rendering:** `dt-ui` parses and renders Markdown + `[[wikilinks]]` + callouts + live code-ref spans + Architecture Map SVG directly in Rust using `dt-index` (no duplicated ref/wikilink parsers in JS).
- **Embedded assets:** Thin vanilla JS/CSS (navigation, `Cmd+K` modal, SVG pan/zoom, SSE live reload, editor scheme picker) plus a vendored minified Mermaid bundle committed under `crates/dt-ui/assets/` and embedded via `include_bytes!`.
- Works 100% offline and complies cleanly with VS Code Webview CSP (no external CDN dependencies).

### 5. URL & API Seams for Phase 2
- Single-vault Phase 1 routes: `/note/<path>`, `/map`, `/api/search`, `/api/events`.
- Reserve `/v/<child-id>/...` prefix so Phase 2 nested vaults layer on cleanly without breaking Phase 1 routes.

### 6. Obsidian Transition
- Keep `.doctrack/`'s plain-Markdown + YAML frontmatter + `[[wikilinks]]` + Mermaid vault format intact (Obsidian users can still open `.doctrack/` if they choose).
- Keep `doctrack obsidian` as an opt-in legacy command (reusing the extracted graph layout module).
- Stop running `doctrack obsidian` automatically during `doctrack init` and `doctrack migrate` so new/migrated repos do not commit `_map.canvas`, `_overview.md`, or `.obsidian/` files by default.
- Replace `obsidian://` hover links and `doctrack.openInObsidian` with `dt-ui` (`doctrack.openViewer`).

---

## Phase 2: Nested `.doctrack` Vaults (`#31`)

### 1. Core Architectural Rule: Parent as Composition Root
- **No sibling-to-sibling vault crosstalk on disk.** Each child vault (`services/billing/.doctrack/`, `apps/web/.doctrack/`) stays 100% self-contained: it documents its internals and its own `interfaces/` boundaries without referencing parent or sibling vaults. Moving a child folder or extracting it into a standalone repo breaks zero links.
- **Parent owns all cross-project bridges:** System-wide `interfaces/`, `concepts/`, `decisions/`, and the top-level architecture map live in the parent vault and link *down* into child vaults.
- **Layout guideline:** Tightly coupled packages sharing code/types stay in a single root vault (`.doctrack/packages/{name}/`); loosely coupled or independently owned sub-projects use nested vaults bridged by the parent.

### 2. Child Discovery & Automatic Subtree Pruning (Hybrid)
- **Explicit child declaration:** Parent's `.doctrack/doctrack.toml` declares real child vaults under `[children]`, mapping a stable short ID to a repo-relative path:
  ```toml
  [children]
  billing = "services/billing"
  auth = "services/auth"
  ```
  Each child vault is located via `vault_location::locate(&parent_root.join(child_rel))`, naturally supporting both `shared` and `personal` child vaults.
- **Automatic code-walk pruning:** `dt-index`'s `WalkDir` code scan automatically prunes *any* nested directory containing a `.doctrack/` folder (whether declared in `[children]` or not). This ensures both declared sub-projects and nested test fixtures (such as `eval/tests/fixture/.doctrack` in this repository) never double-index or pollute the parent's coverage report.

### 3. Parent→Child Link Syntax & Validation
- Syntax: `[[@<child-id>]]` targets the child vault's `_project.md`; `[[@<child-id>/<note-path>]]` (with optional `#heading` / `|alias` / `\|alias` in tables) targets a specific note inside that child.
- Allowed in note prose, Markdown tables, and frontmatter link properties (`depends_on`, `related`, `implements`, etc.).
- Moving a child directory only requires updating its path in parent `doctrack.toml`; parent links using `@<child-id>` remain intact.
- **`doctrack validate` rules:**
  - Verifies `<child-id>` is declared in the current vault's `[children]`, the child vault exists, and the target note resolves unambiguously inside the child.
  - Any `@<id>` link inside a child vault (which does not declare siblings) fails validation automatically, enforcing the no-sibling-crosstalk rule.

### 4. CLI Routing & Rollup
- **Nearest-vault discovery:** Running `doctrack` inside any subdirectory walks up to the nearest enclosing `.doctrack/` (or personal-mode mapped root in `vaults.json`).
- **File-targeted commands (`impact`, `docs`, `nav`):** Automatically route `<file>` to its nearest owning vault (so `doctrack impact services/billing/src/pay.rs` run from the monorepo root targets `services/billing/.doctrack/`).
- **Vault-wide commands (`coverage`, `validate --all`, `refresh`):**
  - Scope to the current (parent) vault by default so large monorepos stay fast.
  - Print a brief summary note when `[children]` are declared.
  - Support `--all-vaults` to run across the parent plus every declared child vault (e.g. for monorepo CI: `doctrack validate --all --all-vaults --strict`).

### 5. LSP & `dt-ui` Multi-Vault Loading
- **Nearest-vault workspace fallback:** If an editor opens a subfolder or single file instead of the repo root, `doctrack-lsp` walks up to the nearest enclosing vault.
- **Eager note headers, lazy code indexes:**
  - On LSP startup at a parent root, eagerly parse note metadata/headers for declared `[children]` (fast Markdown-only pass, no tree-sitter). This makes workspace symbol search (`Cmd+T`), parent `@child` link validation, and `dt-ui`'s vault switcher work immediately.
  - Build a child's tree-sitter code index and start its file watcher lazily on first opened file inside that child subtree or first navigation into that child in `dt-ui`.
- **`dt-ui` parent→child browsing:**
  - Mounts child vaults at `/v/<child-id>/note/...` and `/v/<child-id>/map` with a top-bar vault switcher and breadcrumb back to the parent.
  - Projects parent-owned cross-links as a read-only "Referenced by parent" section when viewing a child note from the parent viewer, without writing upward links into child files.
