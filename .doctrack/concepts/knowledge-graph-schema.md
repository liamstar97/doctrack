---
type: concept
related_features:
  - doctrack-skill
  - dt-index
  - vault-evaluator
last_updated: "2026-12-01"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/claude
---
# Knowledge Graph Schema

## What it is

Doctrack organizes project memory as an Obsidian vault at `.doctrack/` composed of typed nodes (`index`, `feature`, `component`, `concept`, `decision`, `interface`, `guide`, `spec`, `reference`), connected via `[[wikilinks]]`, annotated with a strict three-axis `doctrack/` tag taxonomy (`type`, `status`, `audience`), and illustrated with Mermaid diagrams using `internal-link` classes.

## Where it appears

```mermaid
graph LR
    C[Knowledge Graph Schema] --> F1[doctrack-skill]
    C --> F2[dt-index]
    C --> F3[vault-evaluator]
    class C,F1,F2,F3 internal-link;
```

- [[features/doctrack-skill|doctrack-skill]] — Defines templates, naming rules, tag taxonomy, and resumable `_project.md` checkpointing.
- [[features/dt-index|dt-index]] — Parses frontmatter, `_project.md` File Registry tables, inline refs, and wikilinks in [[components/dt-index/vault-parser|Vault Parser]].
- [[features/vault-evaluator|vault-evaluator]] — Enforces schema compliance (stray tags, stubs, orphan rate, Mermaid checks, and file registry coverage).

## Key decisions

- [[decisions/delegated-vault-io-to-mcpvault|Delegated Vault I/O to mcpvault]] — Separates schema authorship from Obsidian vault mechanics.
