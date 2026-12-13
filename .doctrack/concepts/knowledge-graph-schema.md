---
type: concept
related_features:
  - "[[features/doctrack-skill]]"
  - "[[features/dt-index]]"
  - "[[features/vault-evaluator]]"
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Knowledge Graph Schema"
summary: "Doctrack organizes project memory as an Obsidian vault at .doctrack/ composed of typed nodes, connected via wikilinks, annotated with a strict three-axis doctrack/ tag taxonomy, and illustrated with Mermaid diagrams using internal-link classes."
---
# Knowledge Graph Schema

## What it is

Doctrack organizes project memory as an Obsidian vault at `.doctrack/` composed of typed nodes (`index`, `feature`, `component`, `concept`, `decision`, `interface`, `guide`, `spec`, `reference`), connected via `[[wikilinks]]`, annotated with a strict three-axis `doctrack/` tag taxonomy (`type`, `status`, `audience` defaulting to `doctrack/audience/agent` while accepting legacy `claude`), and illustrated with Mermaid diagrams using `internal-link` classes.

## Where it appears

```mermaid
graph LR
    C[Knowledge Graph Schema] --> F1[doctrack-skill]
    C --> F2[dt-index]
    C --> F3[vault-evaluator]
    class C,F1,F2,F3 internal-link;
```

- [[features/doctrack-skill|doctrack-skill]] — Defines templates (`references/templates.md`), naming rules, tag taxonomy, and resumable `_project.md` checkpointing.
- [[features/dt-index|dt-index]] — Parses notes in [[components/dt-index/vault-parser|Vault Parser]], resolves Obsidian wikilinks (`#heading`/`#^block`/stems), and validates schema compliance in [[components/dt-index/vault-validator|Vault Validator]].
- [[features/vault-evaluator|vault-evaluator]] — Scores graph quality (stray tags, stubs, orphan rate, Mermaid checks, and file registry coverage).

## Key decisions

- [[decisions/dropped-mcpvault-and-moved-cli-first|Dropped mcpvault and Moved CLI-First]] — Replaces `mcpvault` tag/CRUD tools with direct frontmatter authoring and `doctrack validate`.
