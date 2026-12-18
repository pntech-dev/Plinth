# Session Memory & Current State

*Last updated: 2026-12-18*

## Current Status

- **Phase:** `v0.1.0-beta` Release Preparation
- **Git state:** `main` is reserved for verified releases; active development is on `dev` (origin: `https://github.com/pntech-dev/Plinth.git`).
- **Tech stack:** Rust (`eframe`/`egui` + `wgpu` DX12 + `glam` + `typst-as-lib`/`typst-pdf` + `ureq`/`zip`/`semver` + `bincode`/`lz4_flex`), plus `sidecar/plinth-cad-import` and `sidecar/occt-extract` (C++17 OpenCascade extractor).
- **UI/UX design:** Implemented in `src/ui/theme.rs` and `src/ui/*` ("Dark Chrome — Light Canvas", 4-zone layout, EN/RU i18n, vector tree icons, maximized startup).

## Completed

- Stages 1–5: `wgpu` technical illustration renderer (`tech_illust.wgsl`), `R32Uint` GPU picking (`picking.wgsl`), 3D translation gizmo, virtualized assembly tree, step timeline with thumbnails, `.plinth` + `.pcache` (LZ4 + SHA-256), `plinth-cad-import` + `occt-extract`, embedded A4 PDF export (`typst`), GitHub Releases auto-updater.
- Performance & UX Polish:
  - Per-part frustum culling (`src/render/culling.rs`) and hardware instancing with prototype deduplication (`src/render/instancing.rs`).
  - 2x supersampling (SSAA) for offscreen 1920x1080 PDF renders (`src/render/offscreen.rs`, `src/render/offscreen_io.rs`).
  - Undo/Redo stack (`src/app/history.rs`) with drag/text coalescing, top bar controls, and `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`.
  - Dashed explode trajectory lines (`src/ui/explode_lines.rs`), depth-biased origin ghosts (`tech_illust.wgsl`), 0-lag offset updates, and fixed cylinder winding.
  - CI/CD: `.github/workflows/release.yml` builds `occt-extract.exe` via cached `vcpkg` (`opencascade:x64-windows`) and bundles it with OCCT DLLs into `plinth-windows-x64.zip`.
  - E2E pipeline test (`e2e_step_cache_steps_to_pdf_pipeline` in `src/export/mod.rs`).

## Active Next Steps

1. Run `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` in an MSVC environment (`link.exe` on PATH).
2. Push `dev`, open/merge PR into `main`, verify CI (`ci` + `occt-extract` jobs), and tag `v0.1.0-beta` to trigger the `release` job.
3. Smoke-test the published `plinth-windows-x64.zip` on a real `.step` assembly end-to-end.
