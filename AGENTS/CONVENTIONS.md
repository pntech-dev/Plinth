# Project Conventions

## Documentation & Language

- **Code & Technical Docs:** English only (comments, docstrings, commit messages, `AGENTS/` files).
- **User-Facing Docs:** English primary (`README.md`), Russian secondary (`README.ru.md`). Keep both in sync when project overview or setup instructions change.
- **Application Localization:** All user-facing UI strings must use the i18n layer (English default, Russian secondary, extensible to more languages). Ensure bundled/system fonts include Cyrillic glyphs.

## Rust Architecture & Hygiene (per `AGENTS.md`)

- **File Size:** Keep every `.rs` file under 350–400 lines; split into focused submodules if it grows larger.
- **Layer Separation:** Keep `src/ui/`, `src/render/`, `src/cad/`, `src/project.rs`, `src/export/`, and `src/updater.rs` strictly decoupled.
- **Styling:** Never hardcode `Color32`, spacing, `Rounding`, or shadows in `src/ui/*`; always read from `&Theme` in `src/ui/theme.rs`.
- **Error Handling:** No `.unwrap()` or `.expect()` on user files or network responses; use `anyhow::Result` or `thiserror`.
- **Pre-Completion Checks:** Run `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test` before finishing any code task.

## Git Workflow

- **Branching Model:**
  - `main` is reserved strictly for verified, release-ready code and release tags (`v*`). Never commit work-in-progress directly to `main`.
  - `dev` is the primary integration branch for active development.
  - Feature and bugfix branches (`feat/...`, `fix/...`, `chore/...`) branch off `dev` and merge back into `dev`.
- **Commit Messages:** Follow **Conventional Commits** (`type(scope): summary`, e.g., `chore: initialize repository and agent memory`, `feat(ui): add assembly tree panel`, `fix(render): handle empty mesh buffer`). Write all commit messages in English.
- Keep commits focused and atomic.
- Commit `Cargo.lock` for the binary application (`plinth.exe`) for reproducible builds.
- Never commit secrets, `.env` files, `.pcache` files, or local machine/IDE state.
