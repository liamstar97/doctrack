---
type: decision
status: accepted
date: "2026-07-26"
related_features:
  - "[[features/dt-index]]"
  - dt-mcp
  - "[[features/dt-lsp]]"
last_updated: "2026-12-01"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
aliases:
  - "Decision: Separated Verified vs Fuzzy Links"
summary: "Add confidence: MatchConfidence to DocLink, introduce MatchConfidence::is_verified and Index::verified_docs_for_symbol, restrict Tier 3 Fuzzy matching in Doc Matcher to notes lacking any Exact link, and require all factual reporting consumers to filter on is_verified."
---
# Decision: Separated Verified vs Fuzzy Links

## Status

**Accepted**

## Context

Originally, `DocLink` did not carry `MatchConfidence`, so Tier 3 fuzzy title-similarity guesses were counted identically to explicit file references in `coverage_report`, `check_impact`, and `refresh_docs`. Worse, fuzzy matching ran on every note and rewarded noisy matches with higher coverage scores.

## Decision

Add `confidence: MatchConfidence` to `DocLink`, introduce `MatchConfidence::is_verified()` (`Exact` or `Strong`) and `Index::verified_docs_for_symbol`, restrict Tier 3 `Fuzzy` matching in [[components/dt-index/doc-matcher|Doc Matcher]] to notes lacking any `Exact` link (picking only the single file >= `FUZZY_SCORE_THRESHOLD`), and require all factual reporting consumers (`coverage_report`, `check_impact`, `resolve_symbol`, `refresh_docs`) to filter on `is_verified()`.

```mermaid
flowchart TD
    Link[DocLink] --> Check{is_verified?}
    Check -->|Exact / Strong| Fact[Coverage + Impact + Refresh]
    Check -->|Fuzzy| Hint[Navigation Hint Only]
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|-------------|
| Delete Tier 3 fuzzy matching completely | Zero false positives | Loses helpful editor hover/navigation hints on prose-only notes | Useful as an explicitly labeled hint |
| Lower fuzzy threshold without distinguishing tiers | Simpler schema | Continues inflating coverage metrics and generating false impact warnings | Corrupts trust in `refresh_docs` and `--coverage` |

## Consequences

- `coverage_report` and `doctrack-mcp --coverage` report honest verified coverage while surfacing fuzzy link counts separately.
- `docs_for_file` and `doctrack-lsp` hover label fuzzy links clearly as guesses.
- See [[concepts/tiered-confidence-matching|Tiered Confidence Matching]] and [[features/dt-index|dt-index]].
