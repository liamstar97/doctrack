---
type: decision
summary: "Requests were slow because every request read sessions from disk."
---
# Chose memory sessions

## Context
Requests were slow because every request read sessions from disk on each call.

## Decision
Keep sessions in an in-memory map inside SessionStore.
