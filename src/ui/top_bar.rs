//! Top application bar with file actions, undo/redo, status, and update controls.

use egui::{Context, Margin, RichText, Stroke, TopBottomPanel};

use crate::i18n::{I18n, Language};
use crate::project::{CameraAspect, Project};
use crate::render::ViewportMode;
use crate::updater::UpdateStatus;

use super::UiActions;
use super::theme::Theme;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_top_bar(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    project: &Project,
    can_undo: bool,
    can_redo: bool,
    viewport_mode: ViewportMode,
    camera_aspect: CameraAspect,
    orient_mode: bool,
    callout_mode: bool,
    section_enabled: bool,
    update_status: &UpdateStatus,
    status_message: Option<&str>,
    actions: &mut UiActions,
) {
    TopBottomPanel::top("top_bar")
        .min_height(theme.spacing.top_bar_height)
        .frame(top_bar_frame(theme))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                if ui.button(i18n.t("topbar.new_step")).clicked() {
                    actions.new_step = true;
                }
                if ui.button(i18n.t("topbar.open")).clicked() {
                    actions.open_project = true;
                }
                if ui.button(i18n.t("topbar.save")).clicked() {
                    actions.save_project = true;
                }
                let export_btn = egui::Button::new(
                    RichText::new(i18n.t("topbar.export_pdf")).color(theme.colors.text_primary),
                )
                .fill(theme.colors.accent_primary);
                if ui.add(export_btn).clicked() {
                    actions.export_pdf = true;
                }

                ui.separator();
                if ui
                    .add_enabled(can_undo, egui::Button::new(i18n.t("topbar.undo")))
                    .clicked()
                {
                    actions.undo = true;
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new(i18n.t("topbar.redo")))
                    .clicked()
                {
                    actions.redo = true;
                }

                if let Some(msg) = status_message {
                    ui.add_space(theme.spacing.sm);
                    ui.label(RichText::new(msg).color(theme.colors.accent_warning));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lang_label = match i18n.language() {
                        Language::En => "EN",
                        Language::Ru => "RU",
                    };
                    if ui.button(lang_label).clicked() {
                        actions.toggle_language = true;
                    }
                    match update_status {
                        UpdateStatus::Available { version, asset_url } => {
                            let label = format!("Update {version}");
                            let btn = egui::Button::new(
                                RichText::new(label)
                                    .monospace()
                                    .color(theme.colors.accent_warning),
                            );
                            if ui.add_enabled(asset_url.is_some(), btn).clicked() {
                                actions.install_update = true;
                            }
                        }
                        UpdateStatus::Checking => {
                            ui.add_enabled(false, egui::Button::new("..."));
                        }
                        _ => {
                            if ui.button(i18n.t("topbar.check_updates")).clicked() {
                                actions.check_updates = true;
                            }
                        }
                    }
                    if ui.button(i18n.t("topbar.fit_view")).clicked() {
                        actions.fit_view = true;
                    }
                    let mode_label = match viewport_mode {
                        ViewportMode::Shaded => i18n.t("topbar.mode_shaded"),
                        ViewportMode::Illustration => i18n.t("topbar.mode_illust"),
                    };
                    if ui.button(mode_label).clicked() {
                        actions.toggle_viewport_mode = true;
                    }
                    if ui
                        .button(camera_aspect.label())
                        .on_hover_text(i18n.t("topbar.aspect_tooltip"))
                        .clicked()
                    {
                        actions.toggle_camera_aspect = true;
                    }
                    let orient_btn = if orient_mode {
                        egui::Button::new(
                            RichText::new(i18n.t("topbar.orient_face"))
                                .color(theme.colors.text_primary),
                        )
                        .fill(theme.colors.accent_primary)
                    } else {
                        egui::Button::new(i18n.t("topbar.orient_face"))
                    };
                    if ui.add(orient_btn).clicked() {
                        actions.toggle_orient_mode = true;
                    }
                    let callout_btn = if callout_mode {
                        egui::Button::new(
                            RichText::new(i18n.t("topbar.add_callout"))
                                .color(theme.colors.text_primary),
                        )
                        .fill(theme.colors.accent_primary)
                    } else {
                        egui::Button::new(i18n.t("topbar.add_callout"))
                    };
                    if ui.add(callout_btn).clicked() {
                        actions.toggle_callout_mode = true;
                    }
                    let section_btn = if section_enabled {
                        egui::Button::new(
                            RichText::new(i18n.t("topbar.section_cut"))
                                .color(theme.colors.text_primary),
                        )
                        .fill(theme.colors.accent_primary)
                    } else {
                        egui::Button::new(i18n.t("topbar.section_cut"))
                    };
                    if ui.add(section_btn).clicked() {
                        actions.toggle_section = true;
                    }
                    if ui.button(i18n.t("topbar.add_detail_view")).clicked() {
                        actions.create_detail_view = true;
                    }

                    let title = if project.dirty {
                        format!(
                            "{} {}",
                            project.display_name(),
                            i18n.t("app.unsaved_indicator")
                        )
                    } else {
                        project.display_name().to_owned()
                    };
                    ui.label(
                        RichText::new(title)
                            .color(theme.colors.text_secondary)
                            .monospace(),
                    );
                });
            });
        });
}

fn top_bar_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.colors.bg_panel)
        .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
        .inner_margin(Margin::symmetric(
            theme.spacing.sm as i8,
            theme.spacing.xs as i8,
        ))
}
