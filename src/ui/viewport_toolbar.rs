//! Floating top-center CAD toolbars inside the 3D viewport.

use egui::{Align2, Frame, Id, Margin, RichText, Stroke, Ui, vec2};

use crate::i18n::I18n;
use crate::project::CameraAspect;
use crate::render::ViewportMode;
use crate::render::camera::CameraPreset;
use crate::ui::UiActions;
use crate::ui::theme::Theme;

/// Renders two clean floating CAD pills at the top-center of `viewport_rect`.
#[allow(clippy::too_many_arguments)]
pub fn draw_viewport_toolbar(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    viewport_rect: egui::Rect,
    viewport_mode: ViewportMode,
    camera_aspect: CameraAspect,
    orient_mode: bool,
    callout_mode: bool,
    section_enabled: bool,
    actions: &mut UiActions,
) -> Option<CameraPreset> {
    let mut picked_preset = None;

    let area = egui::Area::new(Id::new("viewport_floating_toolbar"))
        .anchor(Align2::CENTER_TOP, vec2(0.0, theme.spacing.md))
        .constrain_to(viewport_rect)
        .interactable(true);

    area.show(ui.ctx(), |ui| {
        ui.spacing_mut().item_spacing = vec2(theme.spacing.sm, theme.spacing.xs);
        ui.horizontal_centered(|ui| {
            // Left pill: CAD & annotation tools
            pill_frame(theme).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(theme.spacing.xs, 0.0);
                ui.horizontal_centered(|ui| {
                    if tool_toggle(ui, theme, i18n.t("topbar.orient_face"), orient_mode) {
                        actions.toggle_orient_mode = true;
                    }
                    if tool_toggle(ui, theme, i18n.t("topbar.add_callout"), callout_mode) {
                        actions.toggle_callout_mode = true;
                    }
                    if tool_btn(ui, theme, i18n.t("topbar.add_detail_view")) {
                        actions.create_detail_view = true;
                    }
                    if tool_toggle(ui, theme, i18n.t("topbar.section_cut"), section_enabled) {
                        actions.toggle_section = true;
                    }
                });
            });

            // Right pill: frame format, render mode, fit, and view presets
            pill_frame(theme).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(theme.spacing.xs, 0.0);
                ui.horizontal_centered(|ui| {
                    if ui
                        .add(
                            egui::Button::new(camera_aspect.label())
                                .fill(theme.colors.bg_surface)
                                .corner_radius(theme.rounding.md),
                        )
                        .on_hover_text(i18n.t("topbar.aspect_tooltip"))
                        .clicked()
                    {
                        actions.toggle_camera_aspect = true;
                    }
                    let mode_label = match viewport_mode {
                        ViewportMode::Shaded => i18n.t("topbar.mode_shaded"),
                        ViewportMode::Illustration => i18n.t("topbar.mode_illust"),
                    };
                    if tool_btn(ui, theme, mode_label) {
                        actions.toggle_viewport_mode = true;
                    }
                    if tool_btn(ui, theme, i18n.t("topbar.fit_view")) {
                        actions.fit_view = true;
                    }
                    ui.menu_button(format!("{} ▾", i18n.t("camera.view_menu")), |ui| {
                        for (preset, key) in [
                            (CameraPreset::Front, "camera.front"),
                            (CameraPreset::Back, "camera.back"),
                            (CameraPreset::Left, "camera.left"),
                            (CameraPreset::Right, "camera.right"),
                            (CameraPreset::Top, "camera.top"),
                            (CameraPreset::Bottom, "camera.bottom"),
                        ] {
                            if ui.button(i18n.t(key)).clicked() {
                                picked_preset = Some(preset);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        for (preset, key) in [
                            (CameraPreset::IsoFrontLeft, "camera.iso_fl"),
                            (CameraPreset::IsoFrontRight, "camera.iso_fr"),
                            (CameraPreset::IsoBackLeft, "camera.iso_bl"),
                            (CameraPreset::IsoBackRight, "camera.iso_br"),
                        ] {
                            if ui.button(i18n.t(key)).clicked() {
                                picked_preset = Some(preset);
                                ui.close_menu();
                            }
                        }
                    });
                });
            });
        });
    });

    picked_preset
}

fn pill_frame(theme: &Theme) -> Frame {
    Frame::NONE
        .fill(theme.colors.bg_panel)
        .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
        .corner_radius(theme.rounding.lg)
        .shadow(theme.shadows.popup)
        .inner_margin(Margin::symmetric(6, 4))
}

fn tool_btn(ui: &mut Ui, theme: &Theme, label: &str) -> bool {
    ui.add(
        egui::Button::new(label)
            .fill(theme.colors.bg_surface)
            .corner_radius(theme.rounding.md),
    )
    .clicked()
}

fn tool_toggle(ui: &mut Ui, theme: &Theme, label: &str, active: bool) -> bool {
    let btn = if active {
        egui::Button::new(
            RichText::new(label)
                .strong()
                .color(theme.colors.text_primary),
        )
        .fill(theme.colors.accent_primary)
        .stroke(Stroke::NONE)
        .corner_radius(theme.rounding.md)
    } else {
        egui::Button::new(label)
            .fill(theme.colors.bg_surface)
            .corner_radius(theme.rounding.md)
    };
    ui.add(btn).clicked()
}
