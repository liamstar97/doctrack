---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/obsidian.rs
last_updated: "2026-12-14"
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
| `_map.canvas` | Yes | Features arranged in dependency layers with boundary-anchored arrows and compact directory cards for concepts, decisions, and other cross-cutting notes. |
| `components/<feature>/_map.canvas` | Yes | Per-feature component dependency canvas (for features with 2+ components), plus a compact section of related concepts, decisions, and interfaces. |
| `<folder>/_overview.md` | Yes | A landing note per folder with two or more notes: a short callout linking to any component map, then tables of the notes with their summaries. |
| Obsidian snippet `doctrack` | Yes | Folder names and a dot in each note type's color in the file explorer. |
| Obsidian bookmarks | Yes | A Doctrack bookmark group: the project index, the map and each folder overview. |
| Obsidian graph settings | No, personal | Graph color groups by `doctrack/type/*` tag, added ahead of the user's own groups. |
| Obsidian appearance settings | No, personal | Turns the `doctrack` snippet on. Because this file and the graph settings stay out of git, each person runs `doctrack obsidian` once after cloning to get the colors. |

## How it decides

- **Map layout:** `_map.canvas` lays out features in up to four topological dependency layers (up to four cards per row) above a compact cross-cutting directory section. Features with two or more components link to their own `components/<feature>/_map.canvas` drill-down map; standalone features sit cleanly below the connected layers.
- **Arrows:** `pair_dependencies` and `strongest_edges` resolve mutual links, cap outgoing arrows per node, and extract a cycle-free DAG. Arrows anchor cleanly to card edges without floating `"N links"` pills; full dependencies remain listed on each feature card.
- **Overviews:** a folder needs two notes or more. A components subfolder is titled after its feature and links to its component map when present. Decisions list newest first.
- **Ownership:** generated overviews carry a generated marker plus `generated: true` and `generated_hash`, while generated sub-canvases carry `GENERATED_MARKER` (`remove_stale_generated` cleans up stale files). Hand-authored `_overview.md` or sub-canvas files without the marker are skipped and left untouched.
- **Merging:** personal Obsidian files keep every setting the user had. doctrack only replaces its own color groups and its own bookmark group.

## Key symbols

| Symbol | Role |
| --- | --- |
| `obsidian` | Entry point: loads notes, writes maps, overviews, and config, returns `ObsidianReport` (with `feature_maps`). |
| `build_project_canvas`, `build_feature_canvases` | Build the architecture-first `_map.canvas` and per-feature `components/<feature>/_map.canvas` sub-maps. |
| `layout_layered_rows`, `pair_dependencies`, `strongest_edges` | Compute cycle-safe topological layers, barycenter row ordering, and boundary-anchored arrows. |
| `build_overviews` | Writes one landing note per qualifying folder, linking to component maps where present. |
| `stamp_generated` | Adds `generated: true` and the body hash to an overview. |
| `merge_bookmarks`, `merge_graph`, `merge_appearance` | Merge into Obsidian's own settings files. |
| `format_obsidian` | Text report for the CLI. |

> [!info]- Details: links and colors
> Overview tables use relative Markdown links (`[Title](./note.md)`) rather than wikilinks, because a wikilink alias needs a `|` that would split a table cell. Card text on the canvas uses wikilinks, which Obsidian renders as links. Colors come from `TYPE_COLORS`; retired notes (superseded, rejected, deprecated) are gray. Card and group ids are stable hashes, so a rerun with the same notes writes the same file.
