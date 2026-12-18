# Session Memory & Current State

*Last updated: 2026-12-18*

## Current Status

- **Phase:** Core Rust Application Complete (`v0.1.0-beta` Stages 1–5 + sidecar & UI polish implemented)
- **Git state:** `main` is reserved for verified releases; active development is on `dev`.
- **Tech stack:** Rust (`eframe`/`egui` + `wgpu` DX12 + `glam` + `typst-as-lib`/`typst-pdf` + `ureq`/`zip`/`semver` + `bincode`/`lz4_flex`), plus `sidecar/plinth-cad-import` and `sidecar/occt-extract` (C++17 OpenCascade extractor).
- **UI/UX design:** Implemented in `src/ui/theme.rs` and `src/ui/*` ("Dark Chrome — Light Canvas", 4-zone layout, EN/RU i18n, vector tree icons, maximized startup).

## Completed

- Stage 1: `wgpu` two-pass technical illustration renderer (`tech_illust.wgsl`), orbital camera, procedural test assembly.
- Stage 2: `R32Uint` GPU picking (`picking.wgsl`), 3D translation gizmo, hover HUD, step inspector & `PART OFFSET`.
- Stage 3: Virtualized assembly tree (`ScrollArea::show_rows`), step timeline, `.plinth` open/save (`rfd`).
- Stage 4: `.pcache` compressed binary cache (`bincode` + `lz4_flex` + SHA-256), `plinth-cad-import` CLI sidecar, and `occt-extract` C++ OpenCascade extractor.
- Stage 5: Offscreen 1920x1080 PNG renderer, embedded A4 PDF export (`typst-as-lib` + `typst-pdf`), and GitHub Releases auto-updater (`pntech-dev/Plinth`).
- Polish & Refactoring: Step timeline thumbnails, unsaved-changes exit confirmation prompt, GPU part data caching, scene stats, project metadata, dirty guard, and module splitting to enforce the 350–400 line limit (`offscreen.rs`, `pipeline.rs`, `pipeline_builders.rs`, `app/`).

## Active Next Steps

1. Build and bundle `occt-extract.exe` (+ OpenCascade runtime DLLs) in `.github/workflows/release.yml` and local `dist/` so real `.step`/`.stp` imports work out of the box.
2. Add 5M+ polygon render optimizations (hardware instancing, frustum culling) and MSAA/supersampling for offscreen 1920x1080 PDF renders.
3. Run full MSVC `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`, plus end-to-end QA on real 3D CAD assemblies before merging `dev` -> `main` and tagging `v0.1.0-beta`.

## Open Questions

- Exact OCCT `vcpkg` caching / prebuilt binary strategy for `windows-latest` in GitHub Actions.
