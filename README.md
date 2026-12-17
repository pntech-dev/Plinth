# Plinth

[Русская версия](README.ru.md)

**Plinth** (`plinth.exe`) is a native Windows (x64) desktop application built with Rust for creating step-by-step assembly instructions from 3D CAD models (starting with STEP).

Import a 3D STEP assembly, isolate and explode/offset parts across sequential steps, render crisp technical illustrations, and export a structured A4 PDF assembly manual.

## Project Status

🚧 **Active Development (`dev` branch — `v0.1.0-beta` core implemented)**

All core subsystems of the desktop application are implemented and tested (16 workspace unit tests passing). A built-in procedural test assembly is loaded at startup so the full workflow (3D viewport, picking, gizmo, tree, steps, `.plinth`, PDF export) works out of the box even before building the OpenCascade C++ sidecar.

## Current Capabilities

- **3D Technical Illustration Viewport (`wgpu` DX12):**
  - Two-pass `tech_illust.wgsl` shader (flat/cel shading + screen-space depth/normal/part-ID edge outlines).
  - Orbital camera navigation: Orbit (`MMB` / `Alt+LMB`), Pan (`Shift+MMB` / `RMB`), Zoom (`Scroll`), Fit to View (`F`).
- **GPU Picking & 3D Manipulation:**
  - Instant $O(1)$ `R32Uint` GPU picking (`LMB` select, `Ctrl+LMB` multi-select, `Esc` clear) with a floating hover HUD.
  - 3D `X/Y/Z` translation gizmo and numeric `ΔX / ΔY / ΔZ` (mm) inputs + `Reset Offset` in the Step Inspector.
- **Virtualized Assembly Tree & Step Timeline:**
  - Virtualized tree (`ScrollArea::show_rows`) with real-time search, visibility toggles (`👁` / `H`), and bidirectional 3D sync.
  - Step timeline (`+ Add`, `Duplicate`, `◀/▶`, `Delete`, `Left/Right` arrows), `Update Step State`, and dirty-state tracking.
- **Projects & Binary Geometry Cache:**
  - `.plinth` JSON project files (`Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`).
  - `.pcache` LZ4-compressed binary mesh cache with SHA-256 source verification.
- **Embedded A4 PDF Export & Auto-Updater:**
  - Headless 1920×1080 offscreen PNG step rendering + embedded Typst A4 PDF compilation (`typst-as-lib` + `typst-pdf`, no external `typst` binary required) with mini-BOM tables.
  - Background GitHub Releases update check and Windows binary self-replacement.
- **Built-in Localization:** English (default) and Russian (`locales/en.toml`, `locales/ru.toml`), switchable live via the `EN`/`RU` button.

## Prerequisites

- **Rust (Stable)** with `x86_64-pc-windows-msvc` (`rustfmt` and `clippy` components)
- **Visual Studio 2022 Build Tools** (*Desktop development with C++* — MSVC linker `link.exe` + Windows SDK)
- **For real `.step` / `.stp` import (optional):** CMake + `vcpkg` + OpenCascade (`opencascade:x64-windows`)

## Building & Running

### 1. Run the Desktop Application

```powershell
cargo run
```

*(If `rustc` reports `linker 'link.exe' not found` in a plain terminal, run from **x64 Native Tools Command Prompt for VS 2022** or load `vcvars64.bat` first.)*

### 2. Enable Real STEP Import (OpenCascade Sidecar)

Plinth isolates OpenCascade (OCCT) in a separate CLI pipeline (`plinth-cad-import.exe` → `occt-extract.exe`) so C++ dependencies never slow down Rust builds or crash the GUI:

```powershell
# 1. Build the Rust sidecar wrapper (places plinth-cad-import.exe into target\debug\)
cargo build -p plinth-cad-import

# 2. Install OpenCascade via vcpkg (one-time, e.g. in D:\Tools\vcpkg)
git clone https://github.com/microsoft/vcpkg.git D:\Tools\vcpkg
D:\Tools\vcpkg\bootstrap-vcpkg.bat
D:\Tools\vcpkg\vcpkg.exe install opencascade:x64-windows

# 3. Build the C++ OCCT extractor and copy it + runtime DLLs next to plinth.exe
cmake -B sidecar\occt-extract\build -S sidecar\occt-extract -DCMAKE_TOOLCHAIN_FILE=D:\Tools\vcpkg\scripts\buildsystems\vcpkg.cmake
cmake --build sidecar\occt-extract\build --config Release
Copy-Item sidecar\occt-extract\build\Release\occt-extract.exe target\debug\
Copy-Item D:\Tools\vcpkg\installed\x64-windows\bin\*.dll target\debug\
```

### 3. Verification Checks

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Repository Layout

- `src/` — Core Rust application (`ui/`, `render/`, `cad/`, `export/`, `project.rs`, `i18n.rs`, `updater.rs`).
- `sidecar/plinth-cad-import/` — Rust CLI sidecar packing OCCT output into `.pcache`.
- `sidecar/occt-extract/` — C++17 / CMake OpenCascade STEP parser and tessellator.
- `locales/` — Embedded UI translations (`en.toml`, `ru.toml`).
- `.github/workflows/release.yml` — CI & automated Windows release pipeline (`main` and `v*` tags).
- `AGENTS.md` & `AGENTS/` — Mandatory architecture rules, design tokens ([`DESIGN.md`](AGENTS/DESIGN.md)), specs ([`SPEC.md`](AGENTS/SPEC.md)), and cross-session memory.

## Branching & Commits

- `main` — Verified, release-ready code and `v*` release tags only.
- `dev` — Active development and integration branch.
- Commits follow **Conventional Commits** (`feat(...)`, `fix(...)`, `chore(...)`, `ci(...)`).
