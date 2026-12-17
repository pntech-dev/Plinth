//! 3D viewport widget: GPU picking, gizmo manipulation, hover HUD, and camera navigation.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui_wgpu;
use egui::{
    Align2, FontId, Frame, Key, Margin, PointerButton, Pos2, RichText, Sense, Stroke, Ui, vec2,
};
use glam::Vec3;

use crate::project::PartOffset;
use crate::render::ViewportPalette;
use crate::render::camera::OrbitCamera;
use crate::render::gizmo::{self, GizmoAxis, ProjectedGizmo};
use crate::render::mesh::{
    BoundingBox, PART_FLAG_HIDDEN, PART_FLAG_HOVERED, PART_FLAG_SELECTED, PartGpuData, PartInfo,
};
use crate::render::pipeline::ViewportCallback;
use crate::ui::theme::Theme;

const GIZMO_HIT_THRESHOLD_PTS: f32 = 10.0;

/// Mutable interaction state owned by the viewport across frames.
#[derive(Debug)]
pub struct ViewportInteraction {
    pub hovered_part_id: Arc<AtomicU32>,
    pub active_gizmo_axis: Option<GizmoAxis>,
    cached_parts_data: Arc<Vec<PartGpuData>>,
    last_hovered_id: u32,
    parts_dirty: bool,
}

impl Default for ViewportInteraction {
    fn default() -> Self {
        Self {
            hovered_part_id: Arc::new(AtomicU32::new(0)),
            active_gizmo_axis: None,
            cached_parts_data: Arc::new(Vec::new()),
            last_hovered_id: u32::MAX,
            parts_dirty: true,
        }
    }
}

impl ViewportInteraction {
    /// Marks the cached GPU part buffer as needing an update.
    pub fn mark_parts_dirty(&mut self) {
        self.parts_dirty = true;
    }
}

/// Inputs passed to [`render_viewport`] for a single frame.
pub struct ViewportContext<'a> {
    pub camera: &'a mut OrbitCamera,
    pub scene_bounds: BoundingBox,
    pub parts: &'a [PartInfo],
    pub selected_parts: &'a mut Vec<u32>,
    pub hidden_parts: &'a mut HashSet<u32>,
    pub part_offsets: &'a mut HashMap<u32, PartOffset>,
    pub interaction: &'a mut ViewportInteraction,
    pub fit_requested: bool,
    pub dirty: &'a mut bool,
}

/// Renders the interactive 3D viewport, gizmo overlay, and hover HUD pill.
pub fn render_viewport(ui: &mut Ui, theme: &Theme, mut ctx: ViewportContext<'_>) {
    let available = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(available, Sense::click_and_drag());

    let pixels_per_point = ui.ctx().pixels_per_point();
    let width_px = ((rect.width() * pixels_per_point).round() as u32).max(1);
    let height_px = ((rect.height() * pixels_per_point).round() as u32).max(1);
    let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);

    if ctx.fit_requested
        || (!ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::F)))
    {
        ctx.camera.fit_to_bounds(ctx.scene_bounds, aspect);
    }

    if !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Escape)) {
        ctx.selected_parts.clear();
        ctx.interaction.active_gizmo_axis = None;
    }

    if !ui.ctx().wants_keyboard_input()
        && ui.input(|i| i.key_pressed(Key::H))
        && !ctx.selected_parts.is_empty()
    {
        let all_hidden = ctx
            .selected_parts
            .iter()
            .all(|id| ctx.hidden_parts.contains(id));
        for &id in ctx.selected_parts.iter() {
            if all_hidden {
                ctx.hidden_parts.remove(&id);
            } else {
                ctx.hidden_parts.insert(id);
            }
        }
    }

    let hovered_id = ctx.interaction.hovered_part_id.load(Ordering::Relaxed);
    let projected_gizmo = compute_projected_gizmo(
        ctx.parts,
        ctx.selected_parts,
        ctx.part_offsets,
        ctx.camera,
        rect,
    );

    let prev_sel_len = ctx.selected_parts.len();
    let prev_hidden_len = ctx.hidden_parts.len();
    let prev_dirty = *ctx.dirty;
    handle_gizmo_and_selection(ui, &response, &projected_gizmo, hovered_id, &mut ctx);
    if ctx.selected_parts.len() != prev_sel_len
        || ctx.hidden_parts.len() != prev_hidden_len
        || *ctx.dirty != prev_dirty
    {
        ctx.interaction.parts_dirty = true;
    }
    handle_camera_navigation(
        ui,
        &response,
        ctx.camera,
        rect.height(),
        ctx.interaction.active_gizmo_axis.is_some(),
    );

    let cursor_px = response
        .hover_pos()
        .or_else(|| ui.input(|i| i.pointer.latest_pos()))
        .filter(|pos| rect.contains(*pos))
        .map(|pos| {
            let local_x = ((pos.x - rect.min.x) * pixels_per_point).round() as u32;
            let local_y = ((pos.y - rect.min.y) * pixels_per_point).round() as u32;
            [
                local_x.min(width_px.saturating_sub(1)),
                local_y.min(height_px.saturating_sub(1)),
            ]
        });

    if ctx.interaction.parts_dirty || hovered_id != ctx.interaction.last_hovered_id {
        ctx.interaction.cached_parts_data = Arc::new(build_gpu_part_data(
            ctx.parts,
            ctx.selected_parts,
            ctx.hidden_parts,
            ctx.part_offsets,
            hovered_id,
        ));
        ctx.interaction.last_hovered_id = hovered_id;
        ctx.interaction.parts_dirty = false;
    }

    let callback = egui_wgpu::Callback::new_paint_callback(
        rect,
        ViewportCallback {
            view_proj: ctx.camera.view_proj_matrix(aspect),
            palette: ViewportPalette::from(&theme.colors),
            parts_data: Arc::clone(&ctx.interaction.cached_parts_data),
            viewport_size_px: [width_px, height_px],
            cursor_px,
            hovered_part_out: Arc::clone(&ctx.interaction.hovered_part_id),
        },
    );
    ui.painter().add(callback);

    if let Some(gizmo) = &projected_gizmo {
        draw_gizmo_overlay(ui, theme, gizmo, ctx.interaction.active_gizmo_axis);
    }

    if hovered_id != 0
        && let Some(part) = ctx.parts.iter().find(|p| p.id == hovered_id)
    {
        draw_hover_hud(ui, theme, rect, &part.name);
    }
}

fn compute_projected_gizmo(
    parts: &[PartInfo],
    selected_parts: &[u32],
    part_offsets: &HashMap<u32, PartOffset>,
    camera: &OrbitCamera,
    rect: egui::Rect,
) -> Option<ProjectedGizmo> {
    if selected_parts.is_empty() {
        return None;
    }

    let mut sum = Vec3::ZERO;
    let mut count = 0_u32;
    for &id in selected_parts {
        if let Some(part) = parts.iter().find(|p| p.id == id) {
            let off = part_offsets.get(&id).copied().unwrap_or_default();
            sum += part.center + Vec3::new(off.dx, off.dy, off.dz);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }

    let origin_world = sum / (count as f32);
    gizmo::project_gizmo(
        origin_world,
        camera,
        [rect.min.x, rect.min.y],
        [rect.width(), rect.height()],
    )
}

fn handle_gizmo_and_selection(
    ui: &Ui,
    response: &egui::Response,
    projected_gizmo: &Option<ProjectedGizmo>,
    hovered_id: u32,
    ctx: &mut ViewportContext<'_>,
) {
    let primary_down = ui.input(|i| i.pointer.button_down(PointerButton::Primary));
    let alt_down = ui.input(|i| i.modifiers.alt);
    let ctrl_down = ui.input(|i| i.modifiers.ctrl);

    if response.drag_started_by(PointerButton::Primary)
        && !alt_down
        && let (Some(gizmo), Some(pos)) = (projected_gizmo, response.interact_pointer_pos())
    {
        ctx.interaction.active_gizmo_axis =
            gizmo::hit_test_axis([pos.x, pos.y], gizmo, GIZMO_HIT_THRESHOLD_PTS);
    }

    if let Some(axis) = ctx.interaction.active_gizmo_axis {
        if primary_down && response.dragged() {
            if let Some(gizmo) = projected_gizmo {
                let delta = response.drag_delta();
                let world_delta = gizmo::drag_delta_world(axis, [delta.x, delta.y], gizmo);
                if world_delta.length_squared() > 0.0 {
                    for &id in ctx.selected_parts.iter() {
                        let entry = ctx.part_offsets.entry(id).or_default();
                        entry.dx += world_delta.x;
                        entry.dy += world_delta.y;
                        entry.dz += world_delta.z;
                    }
                    *ctx.dirty = true;
                }
            }
        } else if !primary_down {
            ctx.interaction.active_gizmo_axis = None;
        }
        return;
    }

    if response.clicked_by(PointerButton::Primary) && !alt_down {
        if hovered_id == 0 {
            if !ctrl_down {
                ctx.selected_parts.clear();
            }
        } else if ctrl_down {
            if let Some(pos) = ctx.selected_parts.iter().position(|&id| id == hovered_id) {
                ctx.selected_parts.remove(pos);
            } else {
                ctx.selected_parts.push(hovered_id);
            }
        } else {
            ctx.selected_parts.clear();
            ctx.selected_parts.push(hovered_id);
        }
    }
}

fn handle_camera_navigation(
    ui: &Ui,
    response: &egui::Response,
    camera: &mut OrbitCamera,
    viewport_height: f32,
    gizmo_dragging: bool,
) {
    if !gizmo_dragging && response.dragged() {
        let delta = response.drag_delta();
        let (shift, alt, primary, middle, secondary) = ui.input(|i| {
            (
                i.modifiers.shift,
                i.modifiers.alt,
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Middle),
                i.pointer.button_down(PointerButton::Secondary),
            )
        });

        if (middle && shift) || secondary {
            camera.pan(delta.x, delta.y, viewport_height);
        } else if middle || (primary && alt) {
            camera.orbit(delta.x, delta.y);
        }
    }

    if response.hovered() {
        let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
        if scroll_y.abs() > f32::EPSILON {
            camera.zoom(scroll_y);
        }
    }
}

fn build_gpu_part_data(
    parts: &[PartInfo],
    selected_parts: &[u32],
    hidden_parts: &HashSet<u32>,
    part_offsets: &HashMap<u32, PartOffset>,
    hovered_id: u32,
) -> Vec<PartGpuData> {
    let max_id = parts.iter().map(|p| p.id).max().unwrap_or(0) as usize;
    let mut data = vec![PartGpuData::default(); max_id + 1];

    for part in parts {
        let idx = part.id as usize;
        let off = part_offsets.get(&part.id).copied().unwrap_or_default();
        let mut flags = 0_u32;
        if selected_parts.contains(&part.id) {
            flags |= PART_FLAG_SELECTED;
        }
        if part.id == hovered_id {
            flags |= PART_FLAG_HOVERED;
        }
        if hidden_parts.contains(&part.id) {
            flags |= PART_FLAG_HIDDEN;
        }
        data[idx] = PartGpuData {
            offset: [off.dx, off.dy, off.dz],
            flags,
        };
    }

    data
}

fn draw_gizmo_overlay(
    ui: &Ui,
    theme: &Theme,
    gizmo: &ProjectedGizmo,
    active_axis: Option<GizmoAxis>,
) {
    let painter = ui.painter();
    let origin = Pos2::new(gizmo.origin[0], gizmo.origin[1]);
    let axes = [
        (GizmoAxis::X, theme.colors.gizmo_x),
        (GizmoAxis::Y, theme.colors.gizmo_y),
        (GizmoAxis::Z, theme.colors.gizmo_z),
    ];

    for (idx, (axis, color)) in axes.into_iter().enumerate() {
        let tip = Pos2::new(gizmo.tips[idx][0], gizmo.tips[idx][1]);
        let stroke_width = if active_axis == Some(axis) {
            3.5_f32
        } else {
            2.5_f32
        };
        painter.line_segment([origin, tip], Stroke::new(stroke_width, color));
        painter.circle_filled(tip, 4.5, color);
        painter.text(
            tip + vec2(8.0, -8.0),
            Align2::LEFT_BOTTOM,
            axis.label(),
            FontId::monospace(12.0),
            color,
        );
    }
    painter.circle_filled(origin, 4.0, theme.colors.edge_line);
}

fn draw_hover_hud(ui: &Ui, theme: &Theme, viewport_rect: egui::Rect, part_name: &str) {
    let hud_pos = Pos2::new(
        viewport_rect.min.x + theme.spacing.md,
        viewport_rect.max.y - theme.spacing.md,
    );
    egui::Area::new(egui::Id::new("viewport_hover_hud"))
        .anchor(
            Align2::LEFT_BOTTOM,
            vec2(hud_pos.x, hud_pos.y - ui.ctx().screen_rect().max.y),
        )
        .interactable(false)
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(theme.colors.bg_panel)
                .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
                .corner_radius(theme.rounding.lg)
                .shadow(theme.shadows.overlay)
                .inner_margin(Margin::symmetric(
                    theme.spacing.sm as i8,
                    theme.spacing.xs as i8,
                ))
                .show(ui, |ui| {
                    ui.label(RichText::new(part_name).color(theme.colors.text_primary));
                });
        });
}
