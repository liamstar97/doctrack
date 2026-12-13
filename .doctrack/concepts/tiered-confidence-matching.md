---
type: concept
related_features:
  - "[[features/dt-index]]"
  - "[[features/dt-cli]]"
  - "[[features/dt-lsp]]"
last_updated: "2026-12-10"
status: active
tags:
  - doctrack/type/concept
  - doctrack/status/active
  - doctrack/audience/agent
aliases:
  - "Tiered Confidence Matching"
summary: "Every link between a vault note and a code symbol carries a MatchConfidence (Exact < Strong < Fuzzy) reflecting how directly the note proves it documents that symbol."
---
# Tiered Confidence Matching

## What it is

Every link between a vault note and a code symbol carries a `MatchConfidence` (`Exact < Strong < Fuzzy`) reflecting how directly the note proves it documents that symbol. Tier 1 (`Exact`) comes from explicit `files:`/`file-registry` YAML, `_project.md` registry tables, or resolved inline backtick paths; Tier 2 (`Strong`) comes from inline backtick identifiers matching parsed symbols (capped at `MAX_STRONG_FANOUT = 8`); Tier 3 (`Fuzzy`) is a single-file title-similarity fallback only run when no `Exact` link exists.

## Where it appears

```mermaid
graph LR
    C[Tiered Confidence Matching] --> F1[dt-index]
    C --> F2[dt-cli]
    C --> F3[dt-lsp]
    class C,F1,F2,F3 internal-link;
```

- [[features/dt-index|dt-index]] — Computes tiers in [[components/dt-index/doc-matcher|Doc Matcher]] and exposes `MatchConfidence::is_verified()` and `Index::verified_docs_for_symbol`.
- [[features/dt-cli|dt-cli]] — Uses `verified_docs_for_symbol` for `coverage`, `impact`, `resolve`, and `refresh`, while showing fuzzy guesses separately in `docs`.
- [[features/dt-lsp|dt-lsp]] — Surfaces fuzzy guesses explicitly labeled `_(fuzzy match)_` in [[components/dt-lsp/hover-and-definition|Hover and Definition]].

## Key decisions

- [[decisions/separated-verified-vs-fuzzy-links|Separated Verified vs Fuzzy Links]] — Why `Fuzzy` hints are isolated from factual coverage and impact metrics.
