---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/obsidian.rs
last_updated: "2026-12-13"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/human
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
depends_on:
  - "[[components/dt-index/vault-parser|Vault Parser]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Obsidian Browsing"
summary: "Writes the files that make a vault easy for a person to browse in Obsidian: a project map canvas, a landing note per folder, colors by note type and a Doctrack bookmarks group."
---
# Obsidian Browsing

> [!abstract] At a glance
> `doctrack obsidian` turns the link properties into a map and landing pages, so a person can find their way around a vault without reading every note. It rewrites only files it made, and `migrate` runs it too.

## What it writes

| File | Shared in git | What a person sees |
| --- | --- | --- |
| `_map.canvas` | Yes | One box per feature holding its components, side columns for concepts, decisions and the rest, and arrows to the features each one uses most. |
| `<folder>/_overview.md` | Yes | A landing note per folder with two or more notes: a short callout, then tables of the notes with their summaries. |
| Obsidian snippet `doctrack` | Yes | Folder names and a dot in each note type's color in the file explorer. |
| Obsidian bookmarks | Yes | A Doctrack bookmark group: the project index, the map and each folder overview. |
| Obsidian graph settings | No, personal | Graph color groups by `doctrack/type/*` tag, added ahead of the user's own groups. |
| Obsidian appearance settings | No, personal | Turns the `doctrack` snippet on. Because this file and the graph settings stay out of git, each person runs `doctrack obsidian` once after cloning to get the colors. |

## How it decides

- **Map layout:** features sit in a grid of up to three columns, each with its components in three columns below the feature card.
- **Arrows:** a feature's `depends_on` and `used_by` links are counted per target feature. Each feature draws at most three arrows, to its strongest targets, and its card lists every feature it uses.
- **Overviews:** a folder needs two notes or more. A components subfolder is titled after its feature. Decisions list newest first.
- **Ownership:** an overview carries a generated marker plus `generated: true` and a `generated_hash`, so validate flags hand edits. A `_overview.md` without the marker is the user's and is never touched.
- **Merging:** personal Obsidian files keep every setting the user had. doctrack only replaces its own color groups and its own bookmark group.

## Key symbols

| Symbol | Role |
| --- | --- |
| `obsidian` | Entry point: loads notes, writes every file, returns `ObsidianReport`. |
| `build_canvas` | Lays out the JSON Canvas map. |
| `feature_dependencies`, `strongest_edges` | Count links between features and pick the arrows. |
| `build_overviews` | Writes one landing note per qualifying folder. |
| `stamp_generated` | Adds `generated: true` and the body hash to an overview. |
| `merge_bookmarks`, `merge_graph`, `merge_appearance` | Merge into Obsidian's own settings files. |
| `format_obsidian` | Text report for the CLI. |

> [!info]- Details: links and colors
> Overview tables use relative Markdown links (`[Title](./note.md)`) rather than wikilinks, because a wikilink alias needs a `|` that would split a table cell. Card text on the canvas uses wikilinks, which Obsidian renders as links. Colors come from `TYPE_COLORS`; retired notes (superseded, rejected, deprecated) are gray. Card and group ids are stable hashes, so a rerun with the same notes writes the same file.
