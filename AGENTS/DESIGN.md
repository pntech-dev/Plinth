
Design System & UX Architecture (DESIGN.md)


1. Design Philosophy

• Engineering Minimalism: The interface must never compete with the 3D assembly. At least 70–75% of the screen area is dedicated to the 3D viewport.
• "Dark Chrome — Light Canvas" Contrast: Surrounding tool panels use a calm, low-glare industrial dark theme to reduce eye strain during long sessions, while the 3D viewport mimics crisp white technical drafting paper with high-contrast black linework.
• Non-Blocking Workflow: Avoid modal dialogs whenever possible. Step metadata, part offsets, and visibility states are edited directly in docked side panels.

2. Screen Layout & Zones

Plinth uses a rigid 4-zone layout built on egui::TopBottomPanel and egui::SidePanel:
text
+-----------------------------------------------------------------------+

| [File: New STEP | Open | Save | Export PDF]  [project.plinth *] [Upd] |  <- Top Bar (32px)
+-----------------+-----------------------------------+-----------------+

| ASSEMBLY TREE   |                                   | STEP INSPECTOR  |
| [Search...   ]  |                                   | Step Title:     |
|                 |                                   | [_____________] |
| ▼ Machine_Assy  |           3D VIEWPORT             | Instructions:   |
|   👁 Frame      |     (Technical Illustration)      | [             ] |
|   👁 Base       |                                   | [             ] |
|   ▶ Door_Left   |         [X/Y/Z Axis Gizmo]        |-----------------|
|   ▶ Door_Right  |                                   | PART OFFSET     |
|                 |                                   | ΔX: [ 0.0 ] mm  |
|                 |                                   | ΔY: [ 0.0 ] mm  |
|                 |                                   | ΔZ: [ 0.0 ] mm  |
|                 |                                   | [Reset Offset ] |
+-----------------+-----------------------------------+-----------------+

| STEP TIMELINE: [+ Add] [Duplicate] [Delete]     | [Update Step State] |  <- Bottom Panel (130px)
|  +-----------+   +-----------+   +-----------+                        |
|  | 01. Frame |   | 02. Doors |   | 03. Cover |                        |
|  | [Thumb]   |   | [Thumb *] |   | [Thumb]   |                        |
|  +-----------+   +-----------+   +-----------+                        |
+-----------------------------------------------------------------------+

Zone Specifications:

1. Top Bar (TopBottomPanel::top, fixed height 32px):
	• Left: Compact action buttons (New STEP, Open, Save, Export PDF).
	• Center: Active .plinth filename with an unsaved dirty indicator (*).
	• Right: Fit View (F) button and a subtle GitHub release update badge.
2. Left Panel — Assembly Tree (SidePanel::left, default width 260px, resizable):
	• Header: Real-time search input with a clear (×) button and a Show All Hidden button.
	• Body: Virtualized tree list (ScrollArea::show_rows for 60+ FPS on 10,000+ nodes) with 14px indentation per hierarchy level.
	• Row Layout: [Visibility Toggle 👁] [Assembly/Part Icon] [Component Name].
3. Right Panel — Step Inspector (SidePanel::right, default width 280px, resizable):
	• Top Section (Active Step): Single-line TextEdit for Step Title, multi-line TextEdit (120px height) for Instructions, and a primary CTA button Update Step State.
	• Bottom Section (Selected Parts): Visible whenever 1 or more parts are selected. Displays numeric DragValue inputs (1.0 mm step) for ΔX, ΔY, ΔZ, plus a Reset Transform button.
4. Bottom Panel — Step Timeline (TopBottomPanel::bottom, fixed height 130px):
	• Toolbar: + Add Step, Duplicate, ◀ / ▶ (reorder), Delete.
	• Card Strip: Horizontal ScrollArea of step cards (140x85px), each displaying the step number, truncated title, and offscreen-rendered thumbnail. The active step card uses a highlighted accent border.

3. Single Source of Truth: Design Tokens (src/ui/theme.rs)

Strict Architectural Rule: Hardcoded colors, pixel spacing, corner radii, or shadow parameters are forbidden inside UI panel files (src/ui/*). Every visual constant lives inside a single Theme struct in src/ui/theme.rs. Changing any token in theme.rs automatically propagates across the entire application.

3.1. Color Tokens (theme.colors)


Industrial Dark UI Chrome


Token Name	HEX	Usage
bg_panel	#1E1F22	Background for side panels, top bar, and bottom timeline
bg_surface	#2B2D30	Input fields (TextEdit, DragValue) and inactive step cards
bg_hover	#35373B	Hover state for tree rows and toolbar buttons
bg_active	#3E4147	Pressed/selected row background
border_subtle	#393B40	1px structural dividers between panels and cards
border_focus	#3B82F6	Focused input outline and active step card border
text_primary	#E6E8EB	Active part names, step titles, primary labels
text_secondary	#B5BAC1	Secondary labels and descriptions
text_muted	#8C919A	Units (mm), placeholders, hidden assembly nodes
accent_primary	#3B82F6	Primary CTAs (Update Step State, Export PDF)
accent_warning	#F59E0B	Unsaved step state dot (*) and update notifications
accent_danger	#EF4444	Destructive actions (Delete Step)


3D Viewport & Technical Illustration Shader (tech_illust.wgsl)

These tokens are uploaded to the GPU uniform buffer so UI and 3D colors remain synchronized:

Token Name	HEX	Usage
viewport_bg	#FFFFFF	Pure white drafting paper background
part_lit	#FFFFFF	Base fill color for faces oriented toward key light
part_shaded	#D4D8DF	Cool light-gray fill for faces angled away from light
edge_line	#111317	Screen-space silhouette (1.5px) and crease (1.0px) outlines
part_highlight	#FF8A3D	Engineering orange tint for active/selected step parts
gizmo_x / y / z	#EF4444 / #22C55E / #3B82F6	Standard CAD RGB axis colors for the 3D translation gizmo


3.2. Spacing Tokens (theme.spacing)

Based on a 4px spatial grid:
• xs: 4.0 — Minimum gap between icons and inline labels.
• sm: 8.0 — Standard inner panel padding and compact widget spacing.
• md: 12.0 — Vertical spacing between distinct inspector sections.
• lg: 16.0 — Outer margins and major layout group separation.
• tree_indent: 14.0 — Horizontal indentation per depth level in the assembly tree.

3.3. Rounding Tokens (theme.rounding)

Crisp, low-radius corners suited for technical/CAD software:
• none: 0.0 — 3D viewport frame and full-bleed panel dividers.
• sm: 2.0 — Small status badges and scrollbars.
• md: 4.0 — Buttons, text inputs, numeric drag fields, and step cards.
• lg: 6.0 — Floating viewport HUD badges and update banners.

3.4. Shadow Tokens (theme.shadows)

• none: Flat docked panels separated strictly by 1px border_subtle lines.
• overlay: Subtle drop shadow (offset: [0, 2], blur: 6, alpha: 40) for floating HUD badges over the white 3D viewport (e.g., hovered part name pill).
• popup: Elevated shadow (offset: [0, 4], blur: 12, alpha: 80) for dropdown menus and update prompts.

4. Typography

• Primary UI Font: Segoe UI (system native on Windows) or bundled Inter.
	• Body & Tree Nodes: 13px Regular.
	• Section Headers: 11px SemiBold, Uppercase, letter-spacing +0.5px, colored text_muted.
• Monospace Font: Consolas or JetBrains Mono (12px) for numeric coordinates (ΔX, ΔY, ΔZ), polygon counts, and SemVer release tags to prevent horizontal jitter during live dragging.

5. UX Patterns & Interaction Rules

1. Viewport Hover HUD: Hovering over any 3D part subtly brightens its tint and renders a floating bottom-left HUD pill (theme.shadows.overlay, theme.rounding.lg) displaying the component's STEP name.
2. Dirty Step Safeguard: Moving the camera or offsetting a part marks the active step card with an accent_warning dot (*) and highlights the Update Step State button so the user never accidentally loses a camera angle.
3. WYSIWYG Export Parity: Step thumbnails and final PDF illustrations use the exact same tech_illust.wgsl pipeline as the main viewport, automatically stripping out the 3D gizmo and hover HUD.
4. Keyboard Shortcuts:
	• F — Fit entire assembly (or selected parts) into view.
	• H — Toggle visibility of selected parts.
	• Esc — Clear current selection.
	• Ctrl + S — Save .plinth project.
	• Left / Right Arrow — Navigate between assembly steps.

6. PDF Output Layout (Typst Template)

Generated manuals follow a standardized A4 portrait technical layout (15mm page margins):
• Document Header: Product title (18pt Bold), export date, and total step count separated by a 1pt horizontal rule.
• Step Block (wrapped in an unbreakable block to prevent page-split orphans):
	1. Step Header: High-contrast black badge with white step number (01) + Step Title (14pt Bold).
	2. Technical Illustration: Full-width 16:9 PNG render framed with a 1px solid #CBD5E1 border.
	3. Instructions: Body text (10.5pt, 1.4 line height).
	4. Step Parts List (Mini-BOM): Compact table listing only the parts highlighted/active in that step (Item #, Part Name, Qty).