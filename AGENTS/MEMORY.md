# Session Memory & Current State

*Last updated: 2026-12-18*

## Current Status

- **Phase:** `v0.1.0-beta` Release Ready
- **Git state:** Active development on `dev` (origin: `https://github.com/pntech-dev/Plinth.git`); `main` is reserved for verified releases.
- **Verification:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace --locked` all pass (24 tests in `plinth`, 1 in `plinth-cad-import`).
- **Tech stack:** Rust (`eframe`/`egui` + `wgpu` DX12 + `glam` + `typst-as-lib`/`typst-pdf` + `ureq`/`zip`/`semver` + `bincode`/`lz4_flex`), plus `sidecar/plinth-cad-import` and `sidecar/occt-extract` (C++17 OpenCascade 8.0.0 extractor).

## Completed

- Stages 1–5: `wgpu` technical illustration & 3D editor viewport, `R32Uint` GPU picking, 3D translation gizmo (free screen-plane + `Shift`-locked XZ + X/Y/Z axes), virtualized assembly tree with auto-scroll, step timeline with thumbnails, `.plinth` + `.pcache` (`%LOCALAPPDATA%\Plinth\cache` with 2 GiB LRU eviction), `plinth-cad-import` + `occt-extract`, embedded A4 PDF export (`typst`), GitHub Releases auto-updater.
- Additional Features & Polish:
  - Per-part frustum culling (`culling.rs`) and hardware instancing (`instancing.rs`).
  - 2x SSAA offscreen 1920x1080 PDF renders (`offscreen.rs`, `offscreen_io.rs`).
  - Undo/Redo stack (`app/history.rs`) with drag/text coalescing and `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`.
  - Dashed explode trajectory lines, depth-biased origin & selected-hidden ghosts, 0-lag offset updates.
  - `ViewportMode::Shaded` / `Illustration` toggle, `Orient to Face` (`orient.rs`), standard camera presets (`camera.rs`), 4-step blocking import modal (`import_modal.rs`), and GOST 2D callouts (`Plain`/`Shelf`, `callouts.rs`, `typst_template.rs`).
  - CI/CD: `.github/workflows/release.yml` builds `occt-extract.exe` via cached `vcpkg` and bundles it with OCCT DLLs into `plinth-windows-x64.zip`.

## Active Next Steps

1. Push `dev` to `origin`, merge `dev` into `main`, and verify GitHub Actions (`ci` + `occt-extract`).
2. Tag `v0.1.0-beta` and push the tag to publish the first GitHub Release (`plinth-windows-x64.zip`).
