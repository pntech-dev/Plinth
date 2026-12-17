AI Coding Agent Rules & Architecture Guidelines (AGENTS.md)

You are developing Plinth (plinth.exe), a native Windows (x64) desktop application built with Rust (eframe/egui + wgpu) for creating step-by-step assembly instructions from 3D STEP models. Strictly follow these architectural, styling, and performance rules across all tasks.

1. Strict Modularity (No Monolithic Files)

• Zero Monoliths: Never dump application logic into main.rs or app.rs. Every feature or subsystem must live in its own dedicated module.
• File Size Limit: Keep every .rs source file under 350–400 lines. If a file grows beyond this threshold, immediately refactor it into focused submodules following the Single Responsibility Principle.
• Strict Layer Separation:
	• src/ui/ — Immediate-mode egui widget rendering and user input event collection only. Forbidden: heavy 3D math, file parsing, disk I/O, or direct wgpu calls inside UI panels.
	• src/render/ — Exclusively GPU state (wgpu), vertex/index buffers, WGSL shaders, orbital camera math, GPU picking, and offscreen rendering. Must remain decoupled from egui widget logic.
	• src/cad/ — OpenCascade STEP parsing, assembly hierarchy extraction, parallel mesh tessellation (rayon), and .pcache binary serialization.
	• src/project.rs — Pure data structures (.plinth project schema, step states, dirty tracking) and JSON serialization.
	• src/export/ — Offscreen batch rendering and typst PDF compilation.
	• src/updater.rs — Background GitHub Releases version checking and Windows binary self-replacement.

2. Single Source of Truth for Styling (src/ui/theme.rs)

• No Hardcoded Visuals: Inside src/ui/*, it is strictly forbidden to use raw Color32::from_rgb(...), hardcoded pixel spacing (add_space(12.0)), hardcoded corner radii (Rounding::same(4.0)), or ad-hoc shadow definitions.
• Centralized Theme Struct: All visual constants must reside in src/ui/theme.rs inside the Theme struct (theme.colors, theme.spacing, theme.rounding, theme.shadows) as defined in DESIGN.md.
• Global & Component Propagation:
	• On startup, Theme::apply(&egui_ctx) configures global egui::Visuals and egui::Style.
	• Custom widgets (step timeline cards, viewport HUD pills, tree rows) must accept &Theme and read directly from its token fields so that modifying a single value in theme.rs updates the entire application.
	• Viewport and technical illustration colors (viewport_bg, part_lit, part_shaded, edge_line, part_highlight) must be synchronized from theme.colors into the GPU uniform buffer.

3. High Performance (5M+ Polygon Target)

• Never Block the UI Thread: STEP file loading, mesh tessellation, .pcache read/write, PDF export, and GitHub update checks must execute on background threads (std::thread or rayon), reporting progress and results back to App via channels (std::sync::mpsc or crossbeam_channel).
• List Virtualization: The assembly tree (src/ui/tree_panel.rs) must use egui::ScrollArea::show_rows so deep assemblies (10,000+ nodes) render at 60+ FPS with zero frame drops.
• Zero Per-Frame Clones: Inside eframe::App::update(), never clone large mesh buffers, assembly trees, or step thumbnail textures on every frame.
• GPU-Driven Picking & Outlines: Part selection must use an offscreen R32Uint ID buffer (picking.wgsl), and technical illustration outlines must be computed via screen-space depth/normal edge detection (tech_illust.wgsl) rather than CPU edge extraction.

4. Error Handling & Code Hygiene

• No Panics in Production Paths: Use anyhow::Result or thiserror for all fallible operations (STEP import, file I/O, network requests, PDF generation). Never call .unwrap() or .expect() on user files or network responses; surface errors cleanly in the UI.
• Clean Compilation: Before completing any task, verify that cargo fmt --check, cargo clippy -- -D warnings, and cargo test pass with zero errors or warnings.