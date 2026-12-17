# Plinth

[Русская версия](README.ru.md)

**Plinth** is a native Windows (x64) desktop application for creating step-by-step assembly instructions for 3D products from CAD models (starting with STEP).

Import a 3D STEP assembly, isolate and explode/offset parts across sequential steps, render crisp technical illustrations, and export a structured A4 PDF assembly manual.

## Project Status

🚧 **Initialization** — Architecture, design tokens, and technical specifications are finalized. Ready for the initial commit and Rust workspace scaffolding.

## Technology Stack

- **Language:** Rust (Stable)
- **GUI:** `eframe` + `egui` (4-zone "Dark Chrome — Light Canvas" workspace, virtualized assembly tree)
- **3D Rendering:** `wgpu` (DirectX 12) + custom WGSL technical illustration & GPU picking shaders + `glam`
- **CAD Import:** Isolated OpenCascade (OCCT) CLI sidecar + `rayon` + binary `.pcache` mesh cache
- **PDF Export:** `typst` (A4 technical manual with step illustrations and mini-BOM)
- **Localization:** Built-in i18n (`locales/en.toml`, `locales/ru.toml`, extensible to additional languages)

## Localization

- **Primary language:** English (codebase, documentation, and default UI)
- **Secondary language:** Russian (`README.ru.md` and UI localization)

## Repository Layout

- `AGENTS.md` — Mandatory architecture, modularity, styling, and performance rules.
- `AGENTS/` — Cross-session project memory (`PROJECT.md`, `MEMORY.md`, `DECISIONS.md`, `CONVENTIONS.md`), plus [`DESIGN.md`](AGENTS/DESIGN.md) and [`SPEC.md`](AGENTS/SPEC.md).
- `README.md` / `README.ru.md` — Project overview in English and Russian.
