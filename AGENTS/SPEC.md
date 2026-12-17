
Project Specification: Plinth (v0.1.0-beta)


1. Overview & Vision

Plinth is a high-performance native Windows (x64) desktop application for rapidly creating step-by-step assembly instructions for any 3D product from CAD models (starting with STEP).
Core Workflow (v0.1.0-beta):
Import a 3D STEP assembly \(\rightarrow \) Select, isolate, and explode/offset parts per assembly step \(\rightarrow \) Render crisp technical illustration images \(\rightarrow \) Export a structured PDF assembly manual.

2. Technology Stack (Windows x64)

• Language: Rust (Stable toolchain, Edition 2021/2024).
• Windowing & UI: eframe + egui (native immediate-mode GUI for instant responsiveness on deep assembly trees).
• 3D Graphics Engine: wgpu (DirectX 12 backend on Windows), custom shaders written in WGSL.
• 3D Math: glam (vectors, matrices, quaternions, camera transforms).
• CAD Parsing & Tessellation: OpenCascade (opencascade crate or an isolated OCCT CLI converter wrapper) with parallel mesh generation via rayon.
• Serialization & File System: serde, serde_json (.plinth project file), bincode + lz4_flex/zstd (.pcache binary mesh cache), rfd (native Windows file dialogs).
• PDF Generation: typst (embedded compilation of structured assembly templates to PDF).
• Auto-Updater: self_update (GitHub Releases integration) or reqwest + semver.
• CI/CD: GitHub Actions.

3. Functional Requirements (v0.1.0-beta)


3.1. Project System & Binary Caching

1. Project File Format (.plinth):
	• Stores the relative/absolute path to the source STEP file (plus a SHA-256 hash to detect source file modifications).
	• Stores product metadata (title, author, creation date) and the ordered list of assembly steps.
	• For each step, stores: step title, step instructions/description, camera transform (eye, target, up, FOV), hidden part IDs, highlighted/active part IDs, and per-part translation offsets (\(\Delta X, \Delta Y, \Delta Z\)).
2. Project Operations:
	• New Project (import .step / .stp file).
	• Save Project (Ctrl+S) / Save As... (Ctrl+Shift+S).
	• Open Project (Ctrl+O) — loads geometry instantly from .pcache and restores all steps.
	• Dirty state indicator (* in window title bar) and unsaved changes confirmation prompt on exit.
3. Geometry Cache (.pcache):
	• On first STEP import, tessellates B-Rep solids in parallel and serializes vertex buffers, normals, index buffers, and the assembly hierarchy tree into a compressed .pcache file alongside the source or in the app cache directory.
	• Subsequent opens bypass OpenCascade completely and upload buffers directly to GPU memory in milliseconds.

3.2. 3D Viewport & Technical Illustration Renderer

1. Performance Target (5M+ Polygons):
	• Static GPU vertex/index buffers with hardware instancing for repeated components (fasteners, brackets, panels).
	• Frustum culling and minimal per-frame CPU allocations.
2. Technical Illustration Shader (tech_illust.wgsl):
	• Shading: Flat/cel-shaded light tones (pure white #FFFFFF to soft cool gray #D4D8DF) driven by directional light without photorealistic textures or specular highlights.
	• Screen-Space Edge Detection: Post-processing pass reading the Depth Buffer (outer part silhouettes) and Normal Buffer (sharp creases, chamfers, and panel edges) to draw crisp 1px–1.5px dark outlines (#111317).
	• Active Step Highlight: Parts selected/installed in the active step are tinted with an engineering accent color (#FF8A3D or #4DA3FF) while preserving black edge outlines.
3. Camera Controls:
	• Smooth Orbit (MMB / Alt+LMB), Pan (Shift+MMB / RMB), Zoom to cursor (Scroll Wheel), and Fit to View (F key) for the full assembly or selected parts.
4. Offscreen High-Res Export:
	• Renders any step's camera state to an offscreen 1920x1080 (with MSAA/supersampling) PNG image with UI overlays and 3D gizmos stripped out.

3.3. Assembly Tree & Part Manipulation

1. Left Panel — Assembly Tree:
	• Hierarchical tree view displaying assemblies, sub-assemblies, and parts using original STEP component names.
	• Real-time search/filter input box and a "Show All Hidden" reset button.
	• Visibility toggle (👁) per part and per sub-assembly.
	• Bidirectional selection sync: clicking a node in the tree highlights it in 3D; clicking a part in 3D expands and scrolls the tree to that node.
2. 3D Selection (GPU Picking):
	• Renders unique part IDs into an offscreen R32Uint texture for instantaneous \(O(1)\) mouse picking on 5M+ polygon scenes.
	• Supports single click (LMB) and multi-select (Ctrl + LMB).
3. Part Translation (Exploded View):
	• Interactive 3D translation gizmo (X, Y, Z axis arrows) to drag selected parts along primary axes.
	• Numeric DragValue inputs (\(\Delta X, \Delta Y, \Delta Z\) in mm) in the Inspector panel for exact offsets.
	• Reset Transform button to snap selected parts back to their assembled origin.

3.4. Step Builder & PDF Manual Export

1. Bottom Panel — Step Timeline:
	• Actions: + Add Step, Duplicate Step, Delete Step, Move Left/Right.
	• Switching steps immediately restores that step's camera position, part visibility, part offsets, and active selection.
2. Right Panel — Step Inspector:
	• Step Title single-line input (e.g., "Step 01: Install Front Access Doors").
	• Instructions multi-line text input (assembly notes, fasteners, tools required).
	• Update Step State button to commit current camera, visibility, and part offsets into the active step and refresh its thumbnail.
3. PDF Report Export:
	• Export PDF action renders all steps offscreen and compiles a clean A4 technical manual via typst containing:
		• Cover header (Product title, date, total step count).
		• Sequential step blocks: Step Number & Title \(\rightarrow \) Technical Illustration (PNG) \(\rightarrow \) Instruction Text \(\rightarrow \) Step Bill of Materials (list of active/highlighted parts in that step).

3.5. Auto-Updater via GitHub Releases

1. Background Update Check:
	• On startup, spawns a background thread querying https://api.github.com/repos/<OWNER>/plinth/releases/latest (and links to https://github.com/<OWNER>/plinth/releases/latest).
	• Compares the release tag (SemVer) against env!("CARGO_PKG_VERSION").
	• Manual Check for Updates trigger in the top bar / Help menu.
2. In-App Update Flow (Windows):
	• Displays a non-intrusive badge/banner with release notes and an Update Now button when a newer version is available.
	• Downloads the plinth-windows-x64.zip release asset, extracts the new binary, renames the running plinth.exe to plinth.exe.old, places the new plinth.exe, and restarts the application.

4. CI/CD Pipeline (GitHub Actions)

Configured in .github/workflows/release.yml:
1. Continuous Integration (on push to main and pull_request):
	• Runs cargo fmt --check, cargo clippy -- -D warnings, cargo build, and cargo test on windows-latest.
2. Automated Release (on tag push v*, e.g., v0.1.0-beta):
	• Builds the optimized release binary (cargo build --release --target x86_64-pc-windows-msvc).
	• Bundles plinth.exe (and any required runtime DLLs) into plinth-windows-x64.zip along with a SHA-256 checksum file.
	• Publishes a GitHub Release with auto-generated release notes and attached ZIP asset for the in-app auto-updater.
