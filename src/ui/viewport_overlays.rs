//! 3D gizmo and hovered-part HUD overlays painted over the 3D viewport.

use std::collections::{HashMap, HashSet};

use egui::{Align2, FontId, Frame, Margin, Pos2, RichText, Stroke, Ui, vec2};
use glam::Vec3;

use crate::i18n::I18n;
use crate::project::PartOffset;
use crate::render::camera::{CameraPreset, OrbitCamera};
use crate::render::gizmo::{self, GizmoAxis, GizmoDragMode, ProjectedGizmo};
use crate::render::mesh::{
    PART_FLAG_HIDDEN, PART_FLAG_HOVERED, PART_FLAG_SELECTED, PartGpuData, PartInfo,
};
use crate::ui::theme::Theme;

pub(super) fn draw_gizmo_overlay(
    ui: &Ui,
    theme: &Theme,
    gizmo: &ProjectedGizmo,
    active_mode: Option<GizmoDragMode>,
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
        let stroke_width = if active_mode == Some(GizmoDragMode::Axis(axis)) {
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
    let center_color = if active_mode == Some(GizmoDragMode::Free) {
        theme.colors.part_highlight
    } else {
        theme.colors.edge_line
    };
    painter.circle_stroke(origin, 7.0, Stroke::new(1.5_f32, center_color));
    painter.circle_filled(origin, 4.0, center_color);
}

pub(super) fn draw_hover_hud(ui: &Ui, theme: &Theme, viewport_rect: egui::Rect, part_name: &str) {
    let hud_pos = Pos2::new(
        viewport_rect.min.x + theme.spacing.md,
        viewport_rect.max.y - theme.spacing.md,
    );
    let max_width = (viewport_rect.width() - theme.spacing.lg * 2.0).clamp(120.0, 300.0);
    egui::Area::new(egui::Id::new("viewport_hover_hud"))
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(hud_pos)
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
                    ui.set_max_width(max_width);
                    ui.add(
                        egui::Label::new(RichText::new(part_name).color(theme.colors.text_primary))
                            .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                });
        });
}

pub(super) fn build_gpu_part_data(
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

pub(super) fn draw_camera_presets_hud(
    ui: &Ui,
    theme: &Theme,
    i18n: &I18n,
    viewport_rect: egui::Rect,
) -> Option<CameraPreset> {
    let mut picked = None;
    let hud_pos = Pos2::new(
        viewport_rect.max.x - theme.spacing.md,
        viewport_rect.min.y + theme.spacing.md,
    );
    egui::Area::new(egui::Id::new("viewport_camera_presets_hud"))
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(hud_pos)
        .interactable(true)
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
                    ui.spacing_mut().item_spacing = vec2(theme.spacing.xs, theme.spacing.xs);
                    ui.horizontal(|ui| {
                        for (preset, key) in [
                            (CameraPreset::Front, "camera.front"),
                            (CameraPreset::Back, "camera.back"),
                            (CameraPreset::Left, "camera.left"),
                            (CameraPreset::Right, "camera.right"),
                            (CameraPreset::Top, "camera.top"),
                            (CameraPreset::Bottom, "camera.bottom"),
                        ] {
                            if ui
                                .small_button(RichText::new(i18n.t(key)).size(11.0))
                                .clicked()
                            {
                                picked = Some(preset);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        for (preset, key) in [
                            (CameraPreset::IsoFrontLeft, "camera.iso_fl"),
                            (CameraPreset::IsoFrontRight, "camera.iso_fr"),
                            (CameraPreset::IsoBackLeft, "camera.iso_bl"),
                            (CameraPreset::IsoBackRight, "camera.iso_br"),
                        ] {
                            if ui
                                .small_button(RichText::new(i18n.t(key)).size(11.0))
                                .clicked()
                            {
                                picked = Some(preset);
                            }
                        }
                    });
                });
        });
    picked
}

pub(super) fn compute_projected_gizmo(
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
