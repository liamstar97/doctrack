---
feature: doctrack-skill
type: feature
doctrack_version: "4.1.0"
files:
  - skills/doctrack/SKILL.md
  - skills/doctrack/references/templates.md
  - skills/doctrack/references/init-workflow.md
  - skills/doctrack/references/migrations.md
  - skills/doctrack/references/harness-integration.md
  - skills/doctrack/references/writing.md
  - skills/doctrack/references/resolve.md
  - skills/doctrack/references/reconcile.md
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
summary: "skills/doctrack/SKILL.md and skills/doctrack/references/ implement the Agent Skills-compliant behavioral specification for coding agents."
---
# doctrack-skill

## Purpose

`skills/doctrack/SKILL.md` and `skills/doctrack/references/` implement the [Agent Skills](https://agentskills.io)-compliant behavioral specification for coding agents. It defines the `.doctrack/` knowledge graph schema, controlled `doctrack/` tag taxonomy (`doctrack/audience/agent` + legacy `claude`), Mermaid conventions, resumable 4-phase initialization, session-start orientation with migration and CLI/skill update-flow notices, branch-merge conflict resolution, and `doctrack` CLI workflows using native file tools (zero `mcpvault` dependency).

## Architecture

```mermaid
flowchart TD
    Init[Session Start] --> Orient[Read _project.md]
    Orient --> Version{v4.0.0?}
    Version -->|no| Migrate[doctrack migrate]
    Version -->|yes| CLI[doctrack coverage / refresh]
    CLI --> Write[Native File Tools + doctrack mv / validate]
```

## Key Files

- `skills/doctrack/SKILL.md` — Lean entrypoint (<150 lines, `metadata.version: "4.0.0"`) with core schema, tag rules, session/edit/refresh loops, and CLI reference. Its "Vault location" paragraph has agents use the folder `doctrack vault path` prints wherever it says `.doctrack/`, and never commit a personal vault. The refresh workflow's last step has agents pass on a reconcile recommendation without starting a pass.
- `skills/doctrack/references/templates.md` — Note frontmatter/body templates and Mermaid/file-path rules.
- `skills/doctrack/references/init-workflow.md` — Resumable 4-phase depth-first init and monorepo workflow. Setup asks the person whether the vault is shared or personal and runs `doctrack init --mode`.
- `skills/doctrack/references/migrations.md` — Version history and v1/v2/v3 → v4 migration guides.
- `skills/doctrack/references/harness-integration.md` — One-command installers (`npx github:Imminent-Latency/doctrack`, `install.sh`, `install.ps1`), `doctrack install-skill`, `skills.sh`, `AGENTS.md` + `@AGENTS.md`, `setup-hooks`, and `doctrack-lsp`.
- `skills/doctrack/references/writing.md` — Numbered prose rules for notes, adapted from Cursor's MIT-licensed `unslop` skill (rule 13 allows parentheses around flags, paths and code; rule 26 allows "harness" for coding harnesses). SKILL.md loads it only when writing or updating notes, applies it to any existing note it edits, and runs an optional one-time "Rewrite notes for style" pass on request.
- `skills/doctrack/references/resolve.md` — How an agent settles merge conflicts in the vault: on its own with `doctrack resolve`, or with a person, one conflict per message with `path:line` links to the note and the code.
- `skills/doctrack/references/reconcile.md` — How an agent runs a reconcile pass the person asked for: mechanical fixes first, then `doctrack reconcile next` and `done` one batch at a time, one commit per batch, `--removed` with a reason for each fact taken out, and `report` for the PR description.

## Dependencies

- **Internal**: Integrates with [[features/dt-cli|dt-cli]] (`doctrack` CLI) and [[features/vault-evaluator|vault-evaluator]].
- **Concepts**: [[concepts/two-half-architecture|Two-Half Architecture]], [[concepts/knowledge-graph-schema|Knowledge Graph Schema]].
- **Decisions**: [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]], [[decisions/adopted-agents-md-and-agent-skills-standard|Adopted AGENTS.md and Agent Skills Standard]], [[decisions/unfreeze-standalone-doctrack|Unfreeze Standalone Doctrack]].
- **Interfaces**: [[interfaces/cli-surface|CLI Surface]].
- **Guides**: [[guides/benchmarking|Benchmarking Guide]].

## API Surface

Triggers: `"doctrack init"`, `"doctrack refresh"`, `"doctrack migrate"`, `"refresh docs"`, `"sync docs"`, `"document this project"`, and proactive post-edit updates.

## Notes

Follows progressive disclosure (`SKILL.md` under 500 lines / `description` under 1,024 chars) so any compatible harness loads minimal metadata at startup and reads `references/*.md` on demand.
