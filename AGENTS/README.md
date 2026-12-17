# AGENTS — Cross-Session Project Memory

This directory serves as persistent memory for AI agents (and human contributors) working on **Plinth** across sessions.

> **Language Rule:** All files inside `AGENTS/` must be written in **English**. Russian is maintained only as a secondary user-facing language (`README.ru.md` and app localization).

## Session Start Checklist

When starting a new session on Plinth, read these files in order to quickly restore context:

1. [`../AGENTS.md`](../AGENTS.md) — Mandatory coding rules, modularity limits, styling rules, and performance constraints.
2. [`PROJECT.md`](PROJECT.md) — What Plinth is, core goals, tech stack, and current phase.
3. [`MEMORY.md`](MEMORY.md) — Current state, recent progress, active priorities, and open questions.
4. [`DECISIONS.md`](DECISIONS.md) — Key architectural, product, and workflow decisions made so far.
5. [`CONVENTIONS.md`](CONVENTIONS.md) — Coding, git, documentation, and localization standards.
6. [`DESIGN.md`](DESIGN.md) & [`SPEC.md`](SPEC.md) — UI/UX design tokens, layout, and functional specifications.

## Maintenance Rules

- **Update `MEMORY.md`** at the end of significant work sessions (what changed, current status, next steps, any new blockers or discoveries).
- **Append to `DECISIONS.md`** whenever a meaningful technical, architectural, UX, or tooling decision is made.
- **Keep entries concise and factual** — optimize for fast context loading at the start of a session.
