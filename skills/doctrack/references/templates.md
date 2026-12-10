# Doctrack Note Templates & Authoring Rules

## `_project.md` (Project Index)

```markdown
---
project: {project-name}
type: index
doctrack_version: "4.0.0"
monorepo: false
initialized: YYYY-MM-DD
last_updated: YYYY-MM-DD
tags:
  - doctrack/type/index
  - doctrack/status/active
  - doctrack/audience/agent
---

# {Project Name}

## Init Progress

Current phase: **complete**

## Features

| Feature | Note | Description | Status |
|---------|------|-------------|--------|

## File Registry

| Source File | Feature | Component |
|------------|---------|-----------|
| src/auth/session.rs | auth | [[components/auth/session-manager|Session Manager]] |
```

## Feature Note (`features/{name}.md`)

```markdown
---
feature: feature-name
type: feature
doctrack_version: "4.0.0"
files:
  - src/path/to/file.ts
last_updated: YYYY-MM-DD
status: active
tags:
  - doctrack/type/feature
  - doctrack/status/active
  - doctrack/audience/agent
---

# Feature Name

## Purpose
What this feature does and why it exists.

## Architecture

```mermaid
flowchart TD
    A[Entry Point] --> B[Service Layer]
    class A,B internal-link;
```

## Key Files
- `src/path/to/file.ts` — Main entry point

## Dependencies
- **Internal**: [[features/auth|Authentication]]
- **Concepts**: [[concepts/data-model|Data Model]]
- **Interfaces**: [[interfaces/api-contract|API Contract]]

## API Surface
Key exports, endpoints, or CLI commands.
```

## Component Note (`components/{feature}/{name}.md`)

```markdown
---
feature: parent-feature
type: component
files:
  - src/path/to/component.ts
last_updated: YYYY-MM-DD
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
---

# Component Name

## Responsibility
Single-sentence summary.

## Internal Logic

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Active : trigger()
    Active --> Idle : complete()
```

## Key Symbols
List key types and functions accurately so `doctrack refresh` detects symbol drift cleanly.

## Relationships
- **Parent feature**: [[features/parent-feature|Parent Feature]]
- **Implements**: [[interfaces/session-contract|Session Contract]]
```

## Concept Note (`concepts/{name}.md`)

```markdown
---
type: concept
related_features:
  - feature-a
  - feature-b
last_updated: YYYY-MM-DD
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/agent
---

# Concept Name

## What it is
Clear explanation of the cross-cutting pattern and why it matters.

## Where it appears

```mermaid
graph LR
    C[Concept] --> F1[Feature A]
    C --> F2[Feature B]
    class C,F1,F2 internal-link;
```

- [[features/feature-a|Feature A]] — How it uses this concept
- [[features/feature-b|Feature B]] — How it uses this concept

## Key decisions
- [[decisions/relevant-decision|Why we chose this approach]]
```

## Decision Note (`decisions/{name}.md`)

Create decisions for non-trivial architectural choices and rejected approaches so future sessions do not re-propose them.

```markdown
---
type: decision
status: accepted
date: YYYY-MM-DD
related_features:
  - feature-a
last_updated: YYYY-MM-DD
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
---

# Decision: Title

## Status
**Accepted** | **Rejected** | **Superseded by [[decisions/other|Other]]**

## Context
Problem statement and constraints.

## Decision
What was chosen (or rejected).

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|-------------|
| Option A | Fast | Fragile | Lacked reliability |

## Consequences
Trade-offs accepted and follow-up impact.
```

## Interface Note (`interfaces/{name}.md`)

```markdown
---
type: interface
implementors:
  - feature-a
consumers:
  - feature-b
last_updated: YYYY-MM-DD
status: active
tags:
  - doctrack/type/interface
  - doctrack/status/active
  - doctrack/audience/agent
---

# Interface: Name

## Contract

```mermaid
classDiagram
    class ServiceContract {
        +execute(input) Result
    }
```

## Implementors
- [[features/feature-a|Feature A]]

## Consumers
- [[features/feature-b|Feature B]]

## Validation rules
Key invariants on the boundary.
```

## Guide (`guides/{name}.md`) & Reference (`references/{name}.md`)

- **Guides** (`doctrack/type/guide`, `doctrack/status/active`, `doctrack/audience/human`): procedural step-by-step instructions only (`setup.md`, `development.md`, `testing.md`, `deployment.md`).
- **References** (`doctrack/type/reference`, `doctrack/status/active`, `doctrack/audience/agent`): imported pre-existing docs (`original_path:` and `files:` in frontmatter).

## Authoring Rules for Clean Indexing

- Use full project-relative paths in `files:` frontmatter and File Registry tables.
- Avoid glob patterns (`*Foo.rs`) or abbreviated `...` paths.
- Keep hypothetical/non-existent filenames inside fenced code blocks — inline backtick paths outside code fences are parsed as real `FileRef`s and checked by `doctrack validate`.
- Always use UTC `YYYY-MM-DD` for `last_updated` because `doctrack refresh` compares against file UTC modification dates.
- Never put `[[wikilinks]]` or `#hex` colors inside `mermaid` fenced blocks.
