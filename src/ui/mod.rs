//! Immediate-mode egui panels and user input event collection.

pub mod inspector;
pub mod theme;
pub mod viewport;

use std::collections::HashMap;

use egui::{CentralPanel, Context, Frame, Margin, RichText, SidePanel, Stroke, TopBottomPanel};

use crate::i18n::{I18n, Language};
use crate::project::{AssemblyStep, PartOffset, Project};
use crate::render::camera::OrbitCamera;
use crate::render::mesh::{BoundingBox, PartInfo};
use theme::Theme;
use viewport::{ViewportContext, ViewportInteraction};

/// User actions emitted by UI panels during a frame.
#[derive(Debug, Default)]
pub struct UiActions {
    pub toggle_language: bool,
    pub fit_view: bool,
}

/// Shared workspace state passed to [`render_workspace`].
pub struct WorkspaceState<'a> {
    pub project: &'a mut Project,
    pub active_step_idx: usize,
    pub camera: &'a mut OrbitCamera,
    pub scene_bounds: BoundingBox,
    pub parts: &'a [PartInfo],
    pub selected_parts: &'a mut Vec<u32>,
    pub part_offsets: &'a mut HashMap<u32, PartOffset>,
    pub interaction: &'a mut ViewportInteraction,
}

/// Renders the 4-zone Plinth workspace layout (`AGENTS/DESIGN.md`).
pub fn render_workspace(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    state: WorkspaceState<'_>,
) -> UiActions {
    let mut actions = UiActions::default();

    render_top_bar(ctx, theme, i18n, state.project, &mut actions);
    render_left_tree_panel(ctx, theme, i18n);

    let step = state.project.steps.get_mut(state.active_step_idx);
    render_right_inspector_panel(
        ctx,
        theme,
        i18n,
        step,
        state.selected_parts,
        state.part_offsets,
        &mut state.project.dirty,
    );
    render_bottom_timeline_panel(ctx, theme, i18n);

    let viewport_frame = Frame::NONE.fill(theme.colors.viewport_bg);
    CentralPanel::default()
        .frame(viewport_frame)
        .show(ctx, |ui| {
            viewport::render_viewport(
                ui,
                theme,
                ViewportContext {
                    camera: state.camera,
                    scene_bounds: state.scene_bounds,
                    parts: state.parts,
                    selected_parts: state.selected_parts,
                    part_offsets: state.part_offsets,
                    interaction: state.interaction,
                    fit_requested: actions.fit_view,
                    dirty: &mut state.project.dirty,
                },
            );
        });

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
                    if ui.button(i18n.t("topbar.fit_view")).clicked() {
                        actions.fit_view = true;
                    }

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

fn render_right_inspector_panel(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    step: Option<&mut AssemblyStep>,
    selected_parts: &[u32],
    part_offsets: &mut HashMap<u32, PartOffset>,
    dirty: &mut bool,
) {
    SidePanel::right("step_inspector_panel")
        .default_width(theme.spacing.right_panel_width)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            inspector::render_inspector(ui, theme, i18n, step, selected_parts, part_offsets, dirty);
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
