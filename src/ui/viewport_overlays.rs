//! 3D gizmo and hovered-part HUD overlays painted over the 3D viewport.

use egui::{Align2, FontId, Frame, Margin, Pos2, RichText, Stroke, Ui, vec2};

use crate::render::gizmo::{GizmoAxis, GizmoDragMode, ProjectedGizmo};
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
