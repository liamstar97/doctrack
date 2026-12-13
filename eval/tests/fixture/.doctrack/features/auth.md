---
type: feature
files:
  - src/auth.ts
  - util.ts
summary: "Checks tokens and stores sessions."
---
# Auth

Checks tokens and stores [sessions](https://example.com/sessions). It calls `verifyToken()` and `missingHelper()` — see [[components/auth/token-check]] and [[nowhere]].

The build writes `out/report.json` and reads `src/deleted.ts`.

Flow: request -> verify -> store.

This sentence is deliberately much too long because it keeps adding clauses about tokens and sessions and stores and checks and more words until it passes the forty word limit that the writing rules set for one sentence in a note.
