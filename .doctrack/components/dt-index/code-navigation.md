---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/refs.rs
  - crates/dt-index/src/nav.rs
last_updated: "2026-12-14"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
depends_on:
  - "[[components/dt-index/symbol-extractor|Symbol Extractor]]"
  - "[[components/dt-index/index-store|Index Store]]"
used_by:
  - "[[components/dt-index/doc-matcher|Doc Matcher]]"
  - "[[components/dt-index/vault-validator|Vault Validator]]"
  - "[[components/dt-cli/nav-command|Nav Command]]"
implements:
  - "[[interfaces/dt-index-api|dt-index API]]"
aliases:
  - "Code Navigation"
summary: "Finds every code reference in a note with its position, works out which definition each one names, and writes the answers to `nav-v1.json` in the vault's `.cache/` folder for editors."
---
# Code Navigation

> [!abstract] At a glance
> `refs::scan` finds the code spans in a note body and frontmatter with their line and column. `nav::resolve_ref` turns each one into a target file and line, or a status that says why it has none. `Index::build` writes the result for the whole vault to `nav-v1.json` in `.doctrack/.cache/`.

## Positions

Lines count from 0 and columns are UTF-16 units, as the language server protocol uses. A span covers the text inside the backticks. A note's `path:N` reference keeps its 1-based line, so code that matches it to a symbol subtracts one.

## Pairs

A name followed by a path names one definition: `` `name` in `path` ``, `` `name` `path` ``, or a table row with the name in one cell and the path in a later one. Only `in`, `from`, `:`, `(`, `|` or a dash may sit between them.

- In a Key Symbols section any such pair counts.
- Elsewhere the name must open its bullet or table cell, because a name in the middle of a sentence ("the test calls render in its setup file") usually names a use, not a definition.

The path in a pair is `paired_only`, so it is not also linked as a file the note documents.

## Status of a reference

| Status | Meaning |
| --- | --- |
| `resolved` | One definition, or one in the note's own files. |
| `ambiguous` | Two to eight definitions; all are listed. |
| `missing` | A paired name defined nowhere. |
| `moved` | A paired name gone from its path but defined in exactly one other file. |
| `stale` | The path does not exist. |

A bare name under three characters, or with more than eight definitions, gets no entry. Globs, gitignored paths and superseded notes are skipped, as `doctrack stale` skips them.

## The cache file

`NavCache::save` writes to a temporary file and renames it, so a reader never sees half a file. `NavCache::load` treats a missing, corrupt or older file as absent. The `files` map lists, for each code file, its symbols and the notes that mention each one.

## Key symbols

| Symbol | Role |
| --- | --- |
| `scan` in `crates/dt-index/src/refs.rs` | Every reference in one note, with its `Span`. |
| `resolve_ref` | Target and status for one reference. |
| `NavCache` | The file editors read. |
| `summarize` | Vault counts for `doctrack nav` and the evaluator. |
| `own_files` | Files a note names in `files:` or its body. |
