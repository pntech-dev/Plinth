//! Immediate-mode egui panels and user input event collection.

pub mod theme;

use egui::{CentralPanel, Context, Frame, Margin, RichText, SidePanel, Stroke, TopBottomPanel};

use crate::i18n::{I18n, Language};
use crate::project::Project;
use theme::Theme;

/// User actions emitted by UI panels during a frame.
#[derive(Debug, Default)]
pub struct UiActions {
    pub toggle_language: bool,
}

/// Renders the 4-zone Plinth workspace layout (`AGENTS/DESIGN.md`).
pub fn render_workspace(ctx: &Context, theme: &Theme, i18n: &I18n, project: &Project) -> UiActions {
    let mut actions = UiActions::default();

    render_top_bar(ctx, theme, i18n, project, &mut actions);
    render_left_tree_panel(ctx, theme, i18n);
    render_right_inspector_panel(ctx, theme, i18n);
    render_bottom_timeline_panel(ctx, theme, i18n);
    render_central_viewport(ctx, theme, i18n);

    actions
}

fn panel_frame(theme: &Theme) -> Frame {
    Frame::NONE
        .fill(theme.colors.bg_panel)
        .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
        .inner_margin(Margin::same(theme.spacing.sm as i8))
}

fn render_top_bar(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    project: &Project,
    actions: &mut UiActions,
) {
    TopBottomPanel::top("top_bar")
        .exact_height(theme.spacing.top_bar_height)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let _ = ui.button(i18n.t("topbar.new_step"));
                let _ = ui.button(i18n.t("topbar.open"));
                let _ = ui.button(i18n.t("topbar.save"));
                let _ = ui.button(i18n.t("topbar.export_pdf"));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lang_label = match i18n.language() {
                        Language::En => "EN",
                        Language::Ru => "RU",
                    };
                    if ui.button(lang_label).clicked() {
                        actions.toggle_language = true;
                    }
                    let _ = ui.button(i18n.t("topbar.check_updates"));
                    let _ = ui.button(i18n.t("topbar.fit_view"));

                    let title = if project.dirty {
                        format!(
                            "{} {}",
                            project.display_name(),
                            i18n.t("app.unsaved_indicator")
                        )
                    } else {
                        project.display_name()
                    };
                    ui.label(RichText::new(title).color(theme.colors.text_secondary));
                });
            });
        });
}

fn render_left_tree_panel(ctx: &Context, theme: &Theme, i18n: &I18n) {
    SidePanel::left("assembly_tree_panel")
        .default_width(theme.spacing.left_panel_width)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            ui.label(RichText::new(i18n.t("panels.assembly_tree")).color(theme.colors.text_muted));
            ui.separator();
        });
}

fn render_right_inspector_panel(ctx: &Context, theme: &Theme, i18n: &I18n) {
    SidePanel::right("step_inspector_panel")
        .default_width(theme.spacing.right_panel_width)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            ui.label(RichText::new(i18n.t("panels.step_inspector")).color(theme.colors.text_muted));
            ui.separator();
        });
}

fn render_bottom_timeline_panel(ctx: &Context, theme: &Theme, i18n: &I18n) {
    TopBottomPanel::bottom("step_timeline_panel")
        .exact_height(theme.spacing.bottom_panel_height)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n.t("panels.step_timeline")).color(theme.colors.text_muted),
                );
                let _ = ui.button(i18n.t("timeline.add_step"));
                let _ = ui.button(i18n.t("timeline.duplicate_step"));
                let _ = ui.button(i18n.t("timeline.delete_step"));
            });
        });
}

fn render_central_viewport(ctx: &Context, theme: &Theme, i18n: &I18n) {
    let viewport_frame = Frame::NONE.fill(theme.colors.viewport_bg);
    CentralPanel::default()
        .frame(viewport_frame)
        .show(ctx, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(i18n.t("panels.viewport_placeholder"))
                        .color(theme.colors.edge_line),
                );
            });
        });
}
