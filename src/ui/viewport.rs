//! 3D viewport widget: GPU picking, gizmo manipulation, hover HUD, and camera navigation.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui_wgpu;
use egui::{Key, PointerButton, Sense, TextureHandle, Ui};

use crate::i18n::I18n;
use crate::project::{CameraAspect, PartOffset, SectionDetailView, SectionPlane, StepCallout};
use crate::render::camera::OrbitCamera;
use crate::render::gizmo::{self, GizmoDragMode, ProjectedGizmo};
use crate::render::mesh::{BoundingBox, PartGpuData, PartInfo};
use crate::render::pipeline::ViewportCallback;
use crate::render::{ViewportMode, ViewportPalette};
use crate::ui::theme::Theme;

const GIZMO_HIT_THRESHOLD_PTS: f32 = 10.0;

/// Mutable interaction state owned by the viewport across frames.
#[derive(Debug)]
pub struct ViewportInteraction {
    pub hovered_part_id: Arc<AtomicU32>,
    pub active_drag_mode: Option<GizmoDragMode>,
    cached_parts_data: Arc<Vec<PartGpuData>>,
    last_hovered_id: u32,
    parts_dirty: bool,
}

impl Default for ViewportInteraction {
    fn default() -> Self {
        Self {
            hovered_part_id: Arc::new(AtomicU32::new(0)),
            active_drag_mode: None,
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
    pub camera_aspect: CameraAspect,
    pub scene_bounds: BoundingBox,
    pub parts: &'a [PartInfo],
    pub selected_parts: &'a mut Vec<u32>,
    pub hidden_parts: &'a mut HashSet<u32>,
    pub part_offsets: &'a mut HashMap<u32, PartOffset>,
    pub interaction: &'a mut ViewportInteraction,
    pub viewport_mode: ViewportMode,
    pub orient_mode: bool,
    pub callout_mode: bool,
    pub callouts: &'a mut [StepCallout],
    pub section: Option<&'a mut Option<SectionPlane>>,
    pub detail_views: &'a mut [SectionDetailView],
    pub detail_textures: &'a HashMap<u64, TextureHandle>,
    pub actions: &'a mut super::UiActions,
    pub dirty: &'a mut bool,
}

/// Renders the interactive 3D viewport, gizmo overlay, and hover HUD pill.
pub fn render_viewport(ui: &mut Ui, theme: &Theme, i18n: &I18n, mut ctx: ViewportContext<'_>) {
    let available = ui.available_size();
    let (outer_rect, _) = ui.allocate_exact_size(available, Sense::hover());
    ui.painter()
        .rect_filled(outer_rect, 0.0, theme.colors.bg_surface);
    let rect = fit_aspect_rect(outer_rect, ctx.camera_aspect.aspect_f32());
    let response = ui.interact(
        rect,
        ui.id().with("viewport_frame"),
        Sense::click_and_drag(),
    );

    let pixels_per_point = ui.ctx().pixels_per_point();
    let width_px = ((rect.width() * pixels_per_point).round() as u32).max(1);
    let height_px = ((rect.height() * pixels_per_point).round() as u32).max(1);
    let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);

    if ctx.actions.fit_view
        || (!ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::F)))
    {
        ctx.camera.fit_to_bounds(ctx.scene_bounds, aspect);
    }

    if !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Escape)) {
        ctx.selected_parts.clear();
        ctx.interaction.active_drag_mode = None;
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
    let projected_gizmo = super::viewport_overlays::compute_projected_gizmo(
        ctx.parts,
        ctx.selected_parts,
        ctx.part_offsets,
        ctx.camera,
        rect,
    );

    if (ctx.orient_mode || ctx.callout_mode) && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    if ctx.orient_mode
        && response.clicked_by(PointerButton::Primary)
        && let Some(pos) = response.interact_pointer_pos()
    {
        ctx.actions.orient_face_click = Some((
            [pos.x, pos.y],
            [rect.min.x, rect.min.y],
            [rect.width(), rect.height()],
        ));
    } else if ctx.callout_mode
        && response.clicked_by(PointerButton::Primary)
        && let Some(pos) = response.interact_pointer_pos()
    {
        ctx.actions.add_callout_click = Some((
            [pos.x, pos.y],
            [rect.min.x, rect.min.y],
            [rect.width(), rect.height()],
        ));
    }

    let changed = if ctx.orient_mode || ctx.callout_mode {
        false
    } else {
        handle_gizmo_and_selection(
            ui,
            &response,
            &projected_gizmo,
            hovered_id,
            rect.height(),
            &mut ctx,
        )
    };
    if changed {
        ctx.interaction.parts_dirty = true;
        ui.ctx().request_repaint();
    }
    let projected_gizmo = if changed {
        super::viewport_overlays::compute_projected_gizmo(
            ctx.parts,
            ctx.selected_parts,
            ctx.part_offsets,
            ctx.camera,
            rect,
        )
    } else {
        projected_gizmo
    };
    handle_camera_navigation(
        ui,
        &response,
        ctx.camera,
        rect.height(),
        ctx.interaction.active_drag_mode.is_some(),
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
        ctx.interaction.cached_parts_data =
            Arc::new(super::viewport_overlays::build_gpu_part_data(
                ctx.parts,
                ctx.selected_parts,
                ctx.hidden_parts,
                ctx.part_offsets,
                hovered_id,
            ));
        ctx.interaction.last_hovered_id = hovered_id;
        ctx.interaction.parts_dirty = false;
    }

    let section_plane = ctx
        .section
        .as_deref()
        .copied()
        .flatten()
        .map(|s| s.to_gpu_vec4())
        .unwrap_or([0.0; 4]);
    let callback = egui_wgpu::Callback::new_paint_callback(
        rect,
        ViewportCallback {
            view_proj: ctx.camera.view_proj_matrix(aspect),
            palette: ViewportPalette::from_theme(&theme.colors, ctx.viewport_mode),
            shaded_mode: ctx.viewport_mode == ViewportMode::Shaded,
            section_plane,
            parts_data: Arc::clone(&ctx.interaction.cached_parts_data),
            viewport_size_px: [width_px, height_px],
            cursor_px,
            hovered_part_out: Arc::clone(&ctx.interaction.hovered_part_id),
        },
    );
    ui.painter().add(callback);

    super::explode_lines::draw_explode_lines(
        ui,
        theme,
        ctx.camera,
        rect,
        ctx.parts,
        ctx.hidden_parts,
        ctx.part_offsets,
        ctx.selected_parts,
    );

    if let Some(gizmo) = &projected_gizmo {
        super::viewport_overlays::draw_gizmo_overlay(
            ui,
            theme,
            gizmo,
            ctx.interaction.active_drag_mode,
        );
    }

    super::callouts::draw_and_edit_callouts(
        ui,
        theme,
        ctx.viewport_mode,
        ctx.camera,
        rect,
        ctx.callouts,
        ctx.hidden_parts,
        ctx.part_offsets,
        ctx.dirty,
    );

    if hovered_id != 0
        && let Some(part) = ctx.parts.iter().find(|p| p.id == hovered_id)
    {
        super::viewport_overlays::draw_hover_hud(ui, theme, rect, &part.name);
    }

    super::detail_views::draw_section_and_details(ui, theme, i18n, rect, &mut ctx);

    let section_enabled = ctx
        .section
        .as_deref()
        .copied()
        .flatten()
        .is_some_and(|s| s.enabled);
    if let Some(preset) = super::viewport_toolbar::draw_viewport_toolbar(
        ui,
        theme,
        i18n,
        outer_rect,
        ctx.viewport_mode,
        ctx.camera_aspect,
        ctx.orient_mode,
        ctx.callout_mode,
        section_enabled,
        ctx.actions,
    ) {
        ctx.camera.set_preset(preset, ctx.scene_bounds, aspect);
    }

    ui.painter().rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0_f32, theme.colors.border_subtle),
        egui::StrokeKind::Inside,
    );
}

fn fit_aspect_rect(outer: egui::Rect, target_aspect: f32) -> egui::Rect {
    let w = outer.width().max(1.0);
    let h = outer.height().max(1.0);
    let (fw, fh) = if w / h > target_aspect {
        (h * target_aspect, h)
    } else {
        (w, w / target_aspect)
    };
    egui::Rect::from_center_size(outer.center(), egui::vec2(fw, fh))
}

fn handle_gizmo_and_selection(
    ui: &Ui,
    response: &egui::Response,
    projected_gizmo: &Option<ProjectedGizmo>,
    hovered_id: u32,
    viewport_height: f32,
    ctx: &mut ViewportContext<'_>,
) -> bool {
    let primary_down = ui.input(|i| i.pointer.button_down(PointerButton::Primary));
    let alt_down = ui.input(|i| i.modifiers.alt);
    let ctrl_down = ui.input(|i| i.modifiers.ctrl);
    let shift_down = ui.input(|i| i.modifiers.shift);

    if response.drag_started_by(PointerButton::Primary) && !alt_down {
        if let (Some(gizmo), Some(pos)) = (projected_gizmo, response.interact_pointer_pos()) {
            ctx.interaction.active_drag_mode =
                gizmo::hit_test_gizmo([pos.x, pos.y], gizmo, GIZMO_HIT_THRESHOLD_PTS);
        }
        if ctx.interaction.active_drag_mode.is_none()
            && hovered_id != 0
            && ctx.selected_parts.contains(&hovered_id)
        {
            ctx.interaction.active_drag_mode = Some(GizmoDragMode::Free);
        }
    }

    if let Some(drag_mode) = ctx.interaction.active_drag_mode {
        let mut modified = false;
        if primary_down && response.dragged() {
            if let Some(gizmo) = projected_gizmo {
                let delta = response.drag_delta();
                let world_delta = match drag_mode {
                    GizmoDragMode::Axis(axis) => {
                        gizmo::drag_delta_world(axis, [delta.x, delta.y], gizmo)
                    }
                    GizmoDragMode::Free => gizmo::drag_delta_free(
                        [delta.x, delta.y],
                        ctx.camera,
                        gizmo.origin_world,
                        viewport_height,
                        shift_down,
                    ),
                };
                if world_delta.length_squared() > 0.0 {
                    for &id in ctx.selected_parts.iter() {
                        let entry = ctx.part_offsets.entry(id).or_default();
                        entry.dx += world_delta.x;
                        entry.dy += world_delta.y;
                        entry.dz += world_delta.z;
                    }
                    *ctx.dirty = true;
                    modified = true;
                }
            }
        } else if !primary_down {
            ctx.interaction.active_drag_mode = None;
        }
        return modified;
    }

    if response.clicked_by(PointerButton::Primary) && !alt_down {
        if hovered_id == 0 {
            if !ctrl_down && !ctx.selected_parts.is_empty() {
                ctx.selected_parts.clear();
                return true;
            }
        } else if ctrl_down {
            if let Some(pos) = ctx.selected_parts.iter().position(|&id| id == hovered_id) {
                ctx.selected_parts.remove(pos);
            } else {
                ctx.selected_parts.push(hovered_id);
            }
            return true;
        } else if ctx.selected_parts.as_slice() != [hovered_id] {
            ctx.selected_parts.clear();
            ctx.selected_parts.push(hovered_id);
            return true;
        }
    }
    false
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
