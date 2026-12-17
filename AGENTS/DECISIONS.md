# Architecture & Project Decisions

Record significant architectural, product, and workflow decisions here so future sessions understand *why* things are the way they are.

---

## ADR-001: Language & Localization Policy

- **Date:** 2026-12-17
- **Status:** Accepted
- **Context:** The project is developed by a Russian-speaking user with English as the primary technical/product language.
- **Decision:**
  - English is the primary language for all codebase identifiers, comments, technical docs, `AGENTS/` files, and primary `README.md`.
  - Russian is the secondary language, maintained via `README.ru.md` and secondary UI localization in the application, with an extensible i18n architecture for additional languages later.
- **Consequences:** Agents always write `AGENTS/` documentation and code in English; user-facing UI strings must go through the i18n layer rather than being hardcoded.

## ADR-002: Cross-Session Agent Memory Structure

- **Date:** 2026-12-17
- **Status:** Accepted
- **Context:** AI agents need fast, reliable context restoration across sessions without re-discovering project goals, decisions, and conventions.
- **Decision:** Maintain an `AGENTS/` directory containing `README.md`, `PROJECT.md`, `MEMORY.md`, `DECISIONS.md`, `CONVENTIONS.md`, `DESIGN.md`, and `SPEC.md`, alongside root `AGENTS.md`.
- **Consequences:** Every session starts by reading `AGENTS.md` and `AGENTS/` and updates `MEMORY.md` / `DECISIONS.md` as the project evolves.

## ADR-003: Core Tech Stack & Module Boundaries

- **Date:** 2026-12-17
- **Status:** Accepted (per `AGENTS.md` & `AGENTS/SPEC.md`)
- **Context:** Plinth targets 5M+ polygon CAD assemblies on Windows x64 with 60+ FPS UI and crisp technical illustration rendering.
- **Decision:** Use Rust (`eframe`/`egui` + `wgpu` DX12 + `glam` + `rayon` + `typst`) with strict layer separation (`src/ui/`, `src/render/`, `src/cad/`, `src/project.rs`, `src/export/`, `src/updater.rs`), 350–400 line max per `.rs` file, and `src/ui/theme.rs` as the single source of truth for all visual tokens.
- **Consequences:** No heavy math/I/O/wgpu calls inside `src/ui/`; no hardcoded colors/spacing/radii in UI widgets; background threads for all blocking work.

## ADR-004: OpenCascade Integration via Isolated CLI Sidecar

- **Date:** 2026-12-17
- **Status:** Accepted
- **Context:** Direct FFI linking against OpenCascade (`opencascade` crate / `vcpkg`) requires heavy C++ builds (30–60+ min), complicates Windows CI, and exposes `plinth.exe` to segfaults on malformed STEP files.
- **Decision:** Integrate OpenCascade as an isolated CLI sidecar (`plinth-cad-import.exe` + OCCT runtime DLLs) invoked asynchronously by `src/cad/`, writing tessellated geometry and assembly trees directly to `.pcache`. Keep `src/cad/` abstracted behind a clean Rust interface so the backend remains swappable.
- **Consequences:** The main Plinth crate stays 100% pure Rust with fast `cargo build`/`clippy`/`test` cycles; OCCT crashes are isolated from the GUI; `plinth-cad-import.exe` and OCCT DLLs are bundled in `plinth-windows-x64.zip`.

## ADR-005: Built-in i18n Architecture

- **Date:** 2026-12-17
- **Status:** Accepted
- **Context:** Plinth launches with English (primary) and Russian (secondary) UI, with plans to support additional languages later.
- **Decision:** Build i18n into the UI from day one using `locales/*.toml` (`en.toml`, `ru.toml`) embedded at compile time and accessed via a lightweight `src/i18n.rs` layer with English fallback. Ensure any bundled fonts (`Inter`, `JetBrains Mono`) include Cyrillic glyph ranges alongside system `Segoe UI`.
- **Consequences:** No hardcoded user-facing strings in `src/ui/*`; adding a new language requires only adding a locale file and registering it in `src/i18n.rs`.
