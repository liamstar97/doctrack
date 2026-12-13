---
type: component
feature: "[[features/auth]]"
depends_on:
  - "[[components/auth/session-store]]"
files:
  - src/auth.ts
summary: "Verifies bearer tokens before a request reaches a route handler"
---
# Token check

## Responsibility
Verifies bearer tokens before a request reaches a route handler.

## Relationships
- **Depends on**: [[components/auth/session-store]]
- **Part of**: [[features/auth]] (owns the token check)
