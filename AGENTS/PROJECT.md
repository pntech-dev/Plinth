# Plinth — Project Overview

## Vision

**Plinth** (`plinth.exe`) is a native Windows (x64) desktop application for creating step-by-step assembly instructions for 3D products from CAD models (starting with STEP).

Core workflow (`v0.1.0-beta`):
1. Import a 3D STEP assembly (`.step` / `.stp`) and cache tessellated geometry (`.pcache`).
2. Select, isolate, and explode/offset parts per assembly step with camera viewpoints and descriptions.
3. Render crisp technical illustrations (`tech_illust.wgsl`) with screen-space edge detection.
4. Export a structured A4 PDF assembly manual via `typst`.

## Technology Stack (Windows x64)

- **Language:** Rust (Stable, Edition 2021/2024)
- **GUI:** `eframe` + `egui` (4-zone layout, virtualized tree, `src/ui/theme.rs` single source of truth)
- **3D Rendering:** `wgpu` (DirectX 12 on Windows) + WGSL shaders (`tech_illust.wgsl`, `picking.wgsl`) + `glam`
- **CAD & Tessellation:** Isolated OpenCascade CLI sidecar (`plinth-cad-import.exe`) + `rayon`
- **Localization (i18n):** Embedded `locales/*.toml` (`en`, `ru`, extensible) via `src/i18n.rs`
- **Serialization & Caching:** `serde`, `serde_json` (`.plinth`), `bincode` + `lz4_flex`/`zstd` (`.pcache`), `rfd`
- **PDF Export:** `typst`
- **Auto-Updater:** GitHub Releases (`self_update` or `reqwest` + `semver`)
- **CI/CD:** GitHub Actions (`.github/workflows/release.yml`, `windows-latest`)

## Localization Strategy

- **Primary:** English (all source code, comments, `AGENTS/` memory, primary `README.md`, default UI).
- **Secondary:** Russian (`README.ru.md` and secondary UI localization), with an extensible i18n layer for future languages.

## Current Phase

- **Phase 0: Initialization**
  - Git repository initialized (no commits yet).
  - `AGENTS.md`, `AGENTS/DESIGN.md`, `AGENTS/SPEC.md`, and `AGENTS/` memory files are in place.
  - Finalizing OpenCascade integration and i18n decisions before the initial commit.
