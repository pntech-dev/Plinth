# Session Memory & Current State

*Last updated: 2026-12-17*

## Current Status

- **Phase:** Initialization (branching, CI/CD, and Cargo scaffold)
- **Git state:** `main` is synced with `origin/main`; active development happens in `dev` (merging into `main` only for verified releases).
- **Tech stack:** Defined in `AGENTS/SPEC.md` (Rust, `eframe`/`egui`, `wgpu`, `glam`, `rayon`, `typst`, isolated OCCT CLI sidecar, built-in i18n).
- **UI/UX design:** Defined in `AGENTS/DESIGN.md` ("Dark Chrome — Light Canvas", 4-zone layout, `theme.rs` tokens).

## Completed

- Created `.gitignore` (Rust/Cargo, `.pcache`, OS/IDE files).
- Created and updated `README.md` (English) and `README.ru.md` (Russian).
- Added `AGENTS.md`, `AGENTS/DESIGN.md`, and `AGENTS/SPEC.md` (cleaned up minor typos).
- Recorded `ADR-001` through `ADR-005` in `AGENTS/DECISIONS.md` (including OCCT CLI sidecar and built-in i18n).
- Synced `AGENTS/` memory files (`README.md`, `PROJECT.md`, `MEMORY.md`, `CONVENTIONS.md`).

## Active Next Steps

1. Make the initial git commit.
2. Scaffold Cargo project (`Cargo.toml`, `src/` module layout per `AGENTS.md`, `src/i18n.rs`, `locales/en.toml`, `locales/ru.toml`).
3. Set `<OWNER>` in `AGENTS/SPEC.md` once the GitHub repository URL is known.

## Open Questions

- GitHub `<OWNER>` for repository and release updater URLs.
