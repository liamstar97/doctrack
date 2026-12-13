---
type: decision
status: accepted
date: "2026-12-12"
related_features:
  - "[[features/dt-cli]]"
last_updated: "2026-12-12"
tags:
  - doctrack/type/decision
  - doctrack/status/accepted
  - doctrack/audience/agent
aliases:
  - "Decision: Guarded Hooks and Opt-In Session Installer"
summary: "Hook configs written by doctrack setup-hooks are committed to the repository, but the doctrack binary is not."
---
# Decision: Guarded Hooks and Opt-In Session Installer

## Status

**Accepted**

## Context

Hook configs written by `doctrack setup-hooks` are committed to the repository, but the `doctrack` binary is not. In fresh cloud agent sessions, CI runners, and new contributor checkouts, the Claude `SessionStart` hook (`doctrack coverage`) and the validation hooks reported errors such as `doctrack: command not found`, and the Git merge driver failed every `.doctrack/*.md` merge.

## Decision

1. Gate every generated hook on `command -v doctrack >/dev/null 2>&1` and exit 0 silently when it fails. The Git merge driver falls back to `git merge-file %A %O %B`, which matches Git's default text merge.
2. Add an opt-in `doctrack setup-hooks --install-script` that writes `.doctrack/hooks/session-start.sh` and points the `SessionStart` hooks at it. The script installs doctrack from GitHub Releases when it is missing (binaries only), then runs `doctrack coverage`. It always exits 0. The script pins the release tag of the doctrack binary that generated it (`DOCTRACK_VERSION` overrides), so installs are reproducible and skip the GitHub "latest release" redirect, which some cloud proxies block.
3. Once the script exists, re-runs of `setup-hooks` and `migrate` keep using it, so the opt-in survives upgrades without extra flags.

```mermaid
flowchart TD
    Hook[SessionStart hook] --> Script{session-start.sh exists?}
    Script -->|no| Guard{doctrack on PATH?}
    Script -->|yes| Inst[install doctrack if missing] --> Guard
    Guard -->|yes| Cov[doctrack coverage]
    Guard -->|no| Skip[exit 0 silently]
```

## Alternatives considered

| Alternative | Pros | Cons | Why rejected |
|-------------|------|------|--------------|
| Install doctrack from every generated hook | Checks always run | Network access and binary installs on every machine without asking | Installing must be an explicit repo choice |
| Print a "doctrack not installed" notice from hooks | Tells users why checks are skipped | Noise in every session and agent context; can read as an error | Silent skip; the installer covers repos that want checks |
| Always install the latest release from the script | No re-run needed after upgrades | Needs the `github.com/.../releases/latest` redirect, which the Claude cloud GitHub proxy rejects with 403 for repos not attached to the session; installs drift from the version the repo was set up with | Pin the generating version; `install.sh` still falls back to `git ls-remote` tags when the redirect fails |
| Separate `SessionStart` installer hook next to the coverage hook | No script file | Claude Code runs a hook event's commands in parallel, so coverage could run before the install finished | One script installs, then runs coverage, in order |

## Consequences

- Committed hook configs are safe in any environment.
- Repos that opt in get working checks in fresh cloud sessions. Those sessions need network access to `raw.githubusercontent.com` and `github.com`.
- See [[components/dt-cli/hooks-and-migrate|Hooks and Migrate]] and [[features/dt-cli|dt-cli]].
