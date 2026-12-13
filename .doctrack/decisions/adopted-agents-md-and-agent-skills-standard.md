---
type: decision
status: accepted
date: "2026-12-10"
related_features:
  - "[[features/doctrack-skill]]"
  - "[[features/dt-cli]]"
last_updated: "2026-12-13"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
aliases:
  - "Decision: Adopted AGENTS.md and Agent Skills Standard"
summary: "Align skills/doctrack/ with the open Agent Skills specification (description under 1,024 chars, license, compatibility, lean SKILL.md under 150 lines, and skills/doctrack/references/*.md progressive disclosure) distributed via npx skills add Imminent-Latency/doctrack into .agents/skills/."
---
# Decision: Adopted AGENTS.md and Agent Skills Standard

## Status

**Accepted**

## Context

Doctrack v3 coupled its distribution and runtime instructions to one LLM and harness: `CLAUDE.md` only, `.claude/skills/`, `doctrack/audience/claude`, a 1,032-char `SKILL.md` description (exceeding the 1,024-char `agentskills.io` limit) with a 1,025-line body, and Claude Code-only settings hooks under .claude/.

## Decision

1. Align `skills/doctrack/` with the open **[Agent Skills](https://agentskills.io)** specification (`description` under 1,024 chars, `license`, `compatibility`, lean `SKILL.md` under 150 lines, and `skills/doctrack/references/*.md` progressive disclosure) distributed via `npx skills add Imminent-Latency/doctrack` into `.agents/skills/`.
2. Standardize project orientation on canonical **`AGENTS.md`** wrapped in `<!-- doctrack:start/end -->` markers, paired with a 1-line `CLAUDE.md` containing `@AGENTS.md` (avoiding git symlinks on Windows and silent shadowing).
3. Switch default audience tag to **`doctrack/audience/agent`** while keeping legacy `doctrack/audience/claude` valid in [[components/dt-index/vault-validator|Vault Validator]].
4. Support multi-harness `doctrack setup-hooks` (`auto`, `claude`, `gemini`, `cursor`, `codex`, `copilot`, `git`) and a 6-case collision-safe `AGENTS.md`/`CLAUDE.md` state machine in `doctrack migrate`.

```mermaid
flowchart TD
    AgentsMD[AGENTS.md canonical] --> Codex[Codex / Cursor / Gemini / Copilot / OpenCode]
    ClaudeShim[CLAUDE.md @AGENTS.md] --> AgentsMD
    Skill[.agents/skills/doctrack] --> AgentsMD
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|--------------|
| Keep `CLAUDE.md` as primary + symlink `AGENTS.md -> CLAUDE.md` | Single file on Unix | Windows Git checkouts break symlinks into 9-byte text pointers; Claude-centric naming | `@AGENTS.md` is cross-platform and aligns with AAIF `AGENTS.md` |
| Auto-merge `AGENTS.md` and `CLAUDE.md` prose on collision | Fewer files to review | Risk of corrupting or dropping custom non-Doctrack rules | `doctrack migrate` preserves 100% of custom rules and flags collisions explicitly |

## Consequences

- Doctrack works seamlessly across Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot, OpenCode, Antigravity, Windsurf, and CI.
- Legacy v3 repositories preserve compatibility via `@AGENTS.md` and `doctrack migrate`.
- See [[features/doctrack-skill|doctrack-skill]] and [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]].
