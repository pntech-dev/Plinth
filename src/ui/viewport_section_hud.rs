//! Floating Section Cut control pill rendered inside the 3D viewport.

use egui::{Align2, DragValue, Frame, Id, Margin, RichText, Stroke, Ui, pos2};

use crate::i18n::I18n;
use crate::project::{SectionAxis, SectionPlane};
use crate::render::mesh::BoundingBox;
use crate::ui::theme::Theme;

/// Renders a floating Section Cut toolbar at the bottom-center of `viewport_rect` when active.
#[allow(clippy::too_many_arguments)]
pub fn draw_viewport_section_hud(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    viewport_rect: egui::Rect,
    bounds: BoundingBox,
    section: &mut Option<SectionPlane>,
    dirty: &mut bool,
    create_detail_view: &mut bool,
) {
    let Some(mut sec) = *section else {
        return;
    };
    if !sec.enabled {
        return;
    }
    let orig = sec;

    let anchor = pos2(
        viewport_rect.center().x,
        viewport_rect.bottom() - theme.spacing.md,
    );
    let area = egui::Area::new(Id::new("viewport_section_hud"))
        .anchor(
            Align2::CENTER_BOTTOM,
            anchor - viewport_rect.center_bottom(),
        )
        .constrain_to(viewport_rect);

    area.show(ui.ctx(), |ui| {
        let frame = Frame::NONE
            .fill(theme.colors.bg_panel)
            .stroke(Stroke::new(1.0_f32, theme.colors.border_focus))
            .corner_radius(theme.rounding.lg)
            .inner_margin(Margin::symmetric(
                theme.spacing.sm as i8,
                theme.spacing.xs as i8,
            ));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n.t("topbar.section_cut"))
                        .strong()
                        .color(theme.colors.text_primary),
                );
                ui.separator();

                for (axis, label) in [
                    (SectionAxis::X, "X"),
                    (SectionAxis::Y, "Y"),
                    (SectionAxis::Z, "Z"),
                ] {
                    let selected = sec.axis == axis;
                    if ui.selectable_label(selected, label).clicked() && !selected {
                        sec.axis = axis;
                        sec.offset_mm = axis_center(bounds, axis);
                    }
                }
                if ui
                    .selectable_label(sec.flip, i18n.t("inspector.section_flip"))
                    .clicked()
                {
                    sec.flip = !sec.flip;
                }

                ui.separator();
                let (min_v, max_v) = axis_range(bounds, sec.axis);
                let speed = ((max_v - min_v) * 0.004).max(0.25);
                ui.spacing_mut().slider_width = 140.0;
                ui.add(egui::Slider::new(&mut sec.offset_mm, min_v..=max_v).show_value(false));
                ui.add(
                    DragValue::new(&mut sec.offset_mm)
                        .speed(speed)
                        .range(min_v..=max_v)
                        .fixed_decimals(1)
                        .suffix(" mm"),
                );

                ui.separator();
                let dv_btn = egui::Button::new(
                    RichText::new(i18n.t("topbar.add_detail_view"))
                        .color(theme.colors.text_primary),
                )
                .fill(theme.colors.accent_primary);
                if ui.add(dv_btn).clicked() {
                    *create_detail_view = true;
                }

                if ui.small_button("×").clicked() {
                    sec.enabled = false;
                }
            });
        });
    });

    if sec != orig {
        *section = Some(sec);
        *dirty = true;
    }
}

pub fn axis_center(bounds: BoundingBox, axis: SectionAxis) -> f32 {
    let c = bounds.center();
    match axis {
        SectionAxis::X => c.x,
        SectionAxis::Y => c.y,
        SectionAxis::Z => c.z,
    }
}

fn axis_range(bounds: BoundingBox, axis: SectionAxis) -> (f32, f32) {
    let (a, b) = match axis {
        SectionAxis::X => (bounds.min.x, bounds.max.x),
        SectionAxis::Y => (bounds.min.y, bounds.max.y),
        SectionAxis::Z => (bounds.min.z, bounds.max.z),
    };
    if (b - a).abs() < 1.0 {
        (a - 50.0, b + 50.0)
    } else {
        let pad = (b - a) * 0.05;
        (a - pad, b + pad)
    }
}
