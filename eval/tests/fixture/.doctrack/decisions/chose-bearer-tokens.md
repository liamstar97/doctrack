---
type: decision
summary: "Use bearer tokens checked by verifyToken on every request."
---
# Chose bearer tokens

## Context
Cookies broke cross-origin calls.

## Decision
**Use bearer tokens checked by verifyToken on every request.** Cookies stay for the docs site.
