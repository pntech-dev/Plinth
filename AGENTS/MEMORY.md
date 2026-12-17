# Session Memory & Current State

*Last updated: 2026-12-17*

## Current Status

- **Phase:** Core Rust Application Complete (`v0.1.0-beta` Stages 1–5 implemented)
- **Git state:** `main` is reserved for verified releases; active development is on `dev`.
- **Tech stack:** Rust (`eframe`/`egui` + `wgpu` DX12 + `glam` + `typst-as-lib`/`typst-pdf` + `ureq`/`zip`/`semver` + `bincode`/`lz4_flex`), 15 unit tests passing.
- **UI/UX design:** Implemented in `src/ui/theme.rs` and `src/ui/*` ("Dark Chrome — Light Canvas", 4-zone layout, EN/RU i18n, maximized startup).

## Completed

- Stage 1: `wgpu` two-pass technical illustration renderer (`tech_illust.wgsl`), orbital camera, procedural test assembly.
- Stage 2: `R32Uint` GPU picking (`picking.wgsl`), 3D translation gizmo, hover HUD, step inspector & `PART OFFSET`.
- Stage 3: Virtualized assembly tree (`ScrollArea::show_rows`), step timeline, `.plinth` open/save (`rfd`).
- Stage 4: `.pcache` compressed binary cache (`bincode` + `lz4_flex` + SHA-256) and async background STEP/OCCT sidecar importer.
- Stage 5: Offscreen 1920x1080 PNG renderer, embedded A4 PDF export (`typst-as-lib` + `typst-pdf`), and GitHub Releases auto-updater.

## Active Next Steps

1. Build/integrate the isolated OpenCascade CLI sidecar (`plinth-cad-import.exe`) to tessellate real `.step`/`.stp` files into `.pcache`.
2. Add step card thumbnails in the bottom timeline and unsaved-changes exit confirmation prompt.
3. End-to-end QA on real 3D CAD assemblies (including 5M+ polygon performance profiling) before merging `dev` -> `main` and tagging `v0.1.0-beta`.

## Open Questions

- GitHub `<OWNER>` for repository and release updater URLs.
