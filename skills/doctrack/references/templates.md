# Doctrack Note Templates & Authoring Rules

## `_project.md` (Project Index)

```markdown
---
project: {project-name}
type: index
doctrack_version: "4.1.0"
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

## Views

![[_views.base#Components by feature]]

## File Registry

The full registry lives in [[references/file-registry|File Registry]].
```

Keep `_project.md` short enough to read in one pass: the feature table, entry points and a link to the registry. Small projects (about 50 source files or fewer) may keep the registry table here instead.

## File Registry (`references/file-registry.md`)

```markdown
---
type: reference
last_updated: YYYY-MM-DD
summary: "Every tracked source file and the note that documents it."
tags:
  - doctrack/type/reference
  - doctrack/status/active
  - doctrack/audience/agent
---

# File Registry

| Source File | Feature | Component |
|------------|---------|-----------|
| src/auth/session.rs | auth | [[components/auth/session-manager\|Session Manager]] |
```

`doctrack` reads registry tables in any note, so moving the table out of `_project.md` keeps code↔doc links intact.

## Feature Note (`features/{name}.md`)

```markdown
---
feature: feature-name
type: feature
doctrack_version: "4.1.0"
aliases:
  - "Feature Name"
summary: "One sentence on what the feature does."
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

## Components

```base
filters:
  and:
    - file.inFolder("components")
    - file.hasLink(this.file)
views:
  - type: table
    name: Components
    order:
      - file.name
      - summary
      - status
      - last_updated
```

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
feature: "[[features/parent-feature]]"
type: component
aliases:
  - "Component Name"
summary: "One sentence on what the component is responsible for."
depends_on:
  - "[[components/parent-feature/other-component|Other Component]]"
used_by:
  - "[[components/parent-feature/caller|Caller]]"
implements:
  - "[[interfaces/session-contract|Session Contract]]"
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

> [!abstract] At a glance
> One to three sentences: what this component is responsible for and when someone would open it.

## How it works

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Active : trigger()
    Active --> Idle : complete()
```

- Short bullets, one idea each, under 60 words.
- Name the file or symbol that does the work.

## Key Symbols

| Symbol | File | Role |
| --- | --- | --- |
| `trigger` | `src/path/to/component.ts` | Starts a run. |
| `complete` | `src/path/to/component.ts` | Ends a run and saves the result. |

## Relationships
- **Depends on**: [[components/parent-feature/other-component|Other Component]] for token lookup (`lookup()`).

> [!info]- Details: edge cases
> Long detail that most readers can skip goes in a collapsed callout like this one, so the note stays short when it opens.
```

Keep key symbols accurate so `doctrack refresh` detects symbol drift cleanly. Give each one its file, in a table row or as `` `name` in `path` `` at the start of a bullet, so editors jump to that definition and `doctrack validate` warns when it moves. A name alone links every definition of it, and `doctrack validate --strict` hints when there are several. A component with one or two symbols can list them in a sentence instead of a table.

The link properties are the list of relationships. The body section adds what a property can't hold: why the link exists and which symbol carries it. Leave the body section out when it would only repeat the properties.

## Concept Note (`concepts/{name}.md`)

```markdown
---
type: concept
aliases:
  - "Concept Name"
summary: "One sentence on the pattern."
related_features:
  - "[[features/feature-a]]"
  - "[[features/feature-b]]"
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
summary: "One sentence on what was chosen."
related_features:
  - "[[features/feature-a]]"
supersedes:
  - "[[decisions/older-decision]]"
last_updated: YYYY-MM-DD
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
---

# Decision: Title

## Status
**Accepted** | **Rejected** | **Superseded by [[decisions/other|Other]]**

When a decision is superseded, set `status: superseded` and the `doctrack/status/superseded` tag, add `superseded_by: "[[decisions/other]]"`, and open the body with a callout:

> [!caution] Superseded
> Replaced by [[decisions/other|Other]] on YYYY-MM-DD. Do not re-propose this approach.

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
summary: "One sentence on the contract."
implementors:
  - "[[features/feature-a]]"
consumers:
  - "[[features/feature-b]]"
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

## Note Shape for People

People open notes in Obsidian to understand a part of the project quickly, so every note should read well at a glance. Agents read the same notes, and short, structured notes serve them too.

| Do | Instead of |
| --- | --- |
| Open with a `> [!abstract] At a glance` callout of one to three sentences. | A long first paragraph or a one-sentence "Responsibility" section that runs 80 words. |
| Use a table for anything with a repeated shape: files, symbols, options, settings, routes, decisions. | A bullet per item, each with the same three facts in a different order. |
| Keep bullets to one idea and under 60 words. | A paragraph written as a bullet. |
| Keep lists to 15 items or fewer, or split them under headings. | One long list that scrolls past the screen. |
| Put long detail in a collapsed `> [!info]- Details: topic` callout at the end of its section. | Per-file walkthroughs that push the main points below the fold. |
| Keep sections short, with `##` headings a person can scan in the outline. | One section that holds everything. |

`doctrack validate` warns about bullets over 60 words (LONG BULLET) and lists over 15 items (LONG LIST). Callouts and fenced code don't count toward either, so moving detail into a collapsed callout is a fix, not a workaround.

## Generated Notes (`_overview.md`, `_map.canvas`)

`doctrack obsidian` writes these; never edit them by hand, since the next run overwrites them. Change the notes they list, then run it again.

- **`_map.canvas` & `<folder>/_map.canvas`:** `_map.canvas` arranges features into topological dependency layers with clean boundary-anchored arrows and compact directory cards for concepts, decisions, and other cross-cutting notes. Features with two or more components also receive a `components/<feature>/_map.canvas` component map showing internal component dependencies and related notes. Cards come from `aliases`, `summary`, `status`, `feature`, `depends_on` and `used_by`, so good properties make a good map.
- **`<folder>/_overview.md`:** a landing note for each folder with two or more notes. It opens with an at-a-glance callout and lists the folder's notes in a table with their summaries. Frontmatter: `type: overview`, `generated: true` and `generated_hash`, tags `doctrack/type/overview`, `doctrack/status/active`, `doctrack/audience/human`. Validate warns if someone edits one by hand.

## Guide (`guides/{name}.md`) & Reference (`references/{name}.md`)

- **Guides** (`doctrack/type/guide`, `doctrack/status/active`, `doctrack/audience/human`): procedural step-by-step instructions only (`setup.md`, `development.md`, `testing.md`, `deployment.md`).
- **References** (`doctrack/type/reference`, `doctrack/status/active`, `doctrack/audience/agent`): short notes that link to pre-existing repo docs (`original_path:` and `files:` in frontmatter, a `summary`, and the doc's path). Link, don't copy: a copy drifts from the original.

## Properties and Links (schema 4.1)

Obsidian treats a quoted wikilink in frontmatter as a real link: it appears in the graph, the backlinks pane and Bases views. `doctrack backlinks`, `validate` and `mv` read these links too.

- Quote every link in a property: `feature: "[[features/auth]]"`. An unquoted `[[...]]` is a YAML list, not a link.
- Use lists for many-valued relationships (`depends_on`, `used_by`, `implements`, `related`, `related_features`, `implementors`, `consumers`, `supersedes`, `superseded_by`). Keep `feature` a single link on components. On a feature note, `feature` stays the plain slug, since it is the note's own id.
- `aliases` holds the note's display title when it differs from the file name. Aliases show up in Obsidian's link suggestions and quick switcher. Obsidian inserts `[[path|Alias]]` from a suggestion, and doctrack does not resolve a bare `[[Alias]]`, so write links with the path. `doctrack validate` warns when two notes share an alias.
- In a table, write a link with an alias as `[[path\|Alias]]`. A bare `|` ends the cell, so Obsidian and GitHub split the link across two cells and it breaks. `doctrack validate` warns about these and `doctrack migrate --vault-only` escapes them.
- `generated: true` marks a note that a script or tool writes, such as a file registry or an endpoint inventory. Keep the audience tag that says who reads it (usually `agent`). The generator also writes `generated_hash: "sha256:<hex>"`, the SHA-256 of the body after the frontmatter with line endings as `\n` and outer whitespace trimmed. `doctrack validate` skips the summary length check on generated notes and warns when the body no longer matches the hash, which means someone edited it by hand. `doctrack migrate --vault-only` records a missing hash from the current body.
- `summary` is one sentence, under about 200 characters, written to the rules in [writing.md](writing.md). Bases views and `doctrack search` show it. `doctrack migrate` drafts summaries from each note's first paragraph; review and rewrite the drafts.
- `.doctrack/_views.base` holds vault-wide views (components by feature, decisions, features, notes not updated in 90 days). Embed one view with `![[_views.base#View name]]`, or put a ```` ```base ```` block in a note; inside an embedded base, `this.file` is the embedding note.

## Authoring Rules for Clean Indexing

- Use full project-relative paths in `files:` frontmatter and File Registry tables.
- Avoid glob patterns (`*Foo.rs`) or abbreviated `...` paths.
- Keep hypothetical/non-existent filenames inside fenced code blocks — inline backtick paths outside code fences are parsed as real `FileRef`s and checked by `doctrack validate`.
- Always use UTC `YYYY-MM-DD` for `last_updated` because `doctrack refresh` compares against file UTC modification dates.
- Never put `[[wikilinks]]` or `#hex` colors inside `mermaid` fenced blocks.
- A Mermaid node with `class ... internal-link;` links to its label, or to its ID when it has no label. Make that label a note path or title (`A[components/auth/session|Session]` or `A[Session Manager]`). `doctrack validate` warns about `internal-link` nodes that match no note; drop the class from nodes that are not notes, such as source files.
