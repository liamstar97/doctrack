---
type: decision
status: accepted
date: "2026-11-30"
related_features:
  - "[[features/doctrack-skill]]"
  - "[[features/dt-index]]"
  - dt-mcp
last_updated: "2026-12-01"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
aliases:
  - "Decision: Unfreeze Standalone Doctrack"
summary: "Unfreeze standalone doctrack: merge the July 2026 correctness and test pass onto main, drop the frozen banners, set up local binary development with direnv and track the repository with its own .doctrack/ vault."
---
# Decision: Unfreeze Standalone Doctrack

## Status

**Accepted** (reverses the 2026-05-18 EOL freeze in commit `62df95b`).

## Context

In May 2026, standalone `doctrack` was marked frozen/EOL in favor of Switchyard, where `dt-index` was vendored as a bundled plugin. However, Switchyard is a much larger runtime commitment (MCP proxy, event bus, OS interposition), whereas standalone `doctrack` (the skill + `doctrack-mcp` + `doctrack-lsp`) is already lightweight, self-contained, and actively used across many projects.

## Decision

Unfreeze standalone `doctrack`, merge the July 2026 correctness and test-coverage pass (`bcc99a5`) onto `main`, remove EOL/frozen banners from `README.md` and `CONTRIBUTING.md`, add an unfreeze note to `docs/ANALYSIS.md`, set up `direnv` via `.envrc` for local binary development, and self-track the repository with its own `.doctrack/` vault.

```mermaid
flowchart LR
    Frozen[62df95b Frozen EOL] -->|merge bcc99a5| Unfrozen[Active Standalone Doctrack]
    Unfrozen --> Direnv[.envrc Local Toolchain]
    Unfrozen --> Vault[Self-Tracked .doctrack Vault]
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|-------------|
| Keep standalone frozen and build only inside Switchyard | Single codebase | Switchyard is a much larger commitment; blocks lightweight skill/indexer iteration used across existing repos | High overhead relative to immediate needs |
| Fork into a brand-new repository | Clean slate | Breaks existing `cargo install --git` URLs, skill references, and commit history | Unnecessary churn for active users |

## Consequences

- `README.md`, `CONTRIBUTING.md`, and `docs/ANALYSIS.md` reflect active standalone development while preserving historical notes.
- `.doctrack/` tracks this repository directly, starting with the §3 backlog in [[references/analysis-backlog|Repository Analysis & Open Backlog]].
- See [[features/doctrack-skill|doctrack-skill]] and [[guides/development|Development Guide]] for ongoing workflow.
