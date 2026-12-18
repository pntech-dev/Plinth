//! Immediate-mode egui panels and user input event collection.

mod callouts;
mod explode_lines;
mod import_modal;
pub mod inspector;
pub mod theme;
pub mod timeline;
mod top_bar;
pub mod tree_panel;
pub mod viewport;
mod viewport_overlays;

use std::collections::{HashMap, HashSet};

use egui::{
    Align2, CentralPanel, Context, Frame, Key, Margin, RichText, SidePanel, Stroke, TextureHandle,
    TopBottomPanel,
};

use crate::cad::AssemblyNode;
use crate::cad::importer::CadImportProgress;
use crate::i18n::I18n;
use crate::project::{AssemblyStep, PartOffset, Project, ProjectMetadata};
use crate::render::ViewportMode;
use crate::render::camera::OrbitCamera;
use crate::render::mesh::{BoundingBox, PartInfo};
use crate::updater::UpdateStatus;
use theme::Theme;
use timeline::TimelineAction;
use tree_panel::TreePanelState;
use viewport::{ViewportContext, ViewportInteraction};

/// Action selected in the unsaved-changes exit confirmation modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitPromptAction {
    SaveAndExit,
    Discard,
    Cancel,
}

/// User actions emitted by UI panels during a frame.
#[derive(Debug, Default)]
pub struct UiActions {
    pub toggle_language: bool,
    pub toggle_viewport_mode: bool,
    pub toggle_orient_mode: bool,
    pub toggle_callout_mode: bool,
    pub orient_face_click: Option<([f32; 2], [f32; 2], [f32; 2])>,
    pub add_callout_click: Option<([f32; 2], [f32; 2], [f32; 2])>,
    pub fit_view: bool,
    pub new_step: bool,
    pub open_project: bool,
    pub save_project: bool,
    pub save_project_as: bool,
    pub export_pdf: bool,
    pub undo: bool,
    pub redo: bool,
    pub check_updates: bool,
    pub install_update: bool,
    pub update_step_state: bool,
    pub timeline_action: Option<TimelineAction>,
    pub exit_prompt_action: Option<ExitPromptAction>,
}

/// Shared workspace state passed to [`render_workspace`].
pub struct WorkspaceState<'a> {
    pub project: &'a mut Project,
    pub active_step_idx: usize,
    pub step_dirty: bool,
    pub assembly_root: &'a AssemblyNode,
    pub tree_state: &'a mut TreePanelState,
    pub camera: &'a mut OrbitCamera,
    pub scene_bounds: BoundingBox,
    pub parts: &'a [PartInfo],
    pub triangle_count: usize,
    pub selected_parts: &'a mut Vec<u32>,
    pub hidden_parts: &'a mut HashSet<u32>,
    pub part_offsets: &'a mut HashMap<u32, PartOffset>,
    pub interaction: &'a mut ViewportInteraction,
    pub thumbnails: &'a HashMap<u64, TextureHandle>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub viewport_mode: ViewportMode,
    pub orient_mode: bool,
    pub callout_mode: bool,
    pub import_progress: Option<&'a CadImportProgress>,
    pub show_exit_prompt: bool,
    pub update_status: &'a UpdateStatus,
    pub status_message: Option<&'a str>,
}

/// Renders the 4-zone Plinth workspace layout (`AGENTS/DESIGN.md`).
pub fn render_workspace(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    state: WorkspaceState<'_>,
) -> UiActions {
    let mut actions = UiActions::default();

    if state.import_progress.is_none() {
        handle_global_shortcuts(ctx, &mut actions);
    }
    top_bar::render_top_bar(
        ctx,
        theme,
        i18n,
        state.project,
        state.can_undo,
        state.can_redo,
        state.viewport_mode,
        state.orient_mode,
        state.callout_mode,
        state.update_status,
        state.status_message,
        &mut actions,
    );
    render_left_tree_panel(
        ctx,
        theme,
        i18n,
        state.assembly_root,
        state.tree_state,
        state.selected_parts,
        state.hidden_parts,
        state.parts.len(),
        state.triangle_count,
    );

    let step = state.project.steps.get_mut(state.active_step_idx);
    render_right_inspector_panel(
        ctx,
        theme,
        i18n,
        &mut state.project.metadata,
        step,
        state.step_dirty,
        state.selected_parts,
        state.part_offsets,
        &mut state.project.dirty,
        &mut actions,
    );

    render_bottom_timeline_panel(
        ctx,
        theme,
        i18n,
        &state.project.steps,
        state.active_step_idx,
        state.step_dirty,
        state.thumbnails,
        &mut actions,
    );

    if let Some(progress) = state.import_progress {
        import_modal::render_import_modal(ctx, theme, i18n, progress);
    } else if state.show_exit_prompt {
        render_exit_prompt(ctx, theme, i18n, &mut actions);
    }

    let active_callouts = state
        .project
        .steps
        .get_mut(state.active_step_idx)
        .map(|s| s.callouts.as_mut_slice())
        .unwrap_or(&mut []);

    let viewport_bg = match state.viewport_mode {
        ViewportMode::Shaded => theme.colors.editor_bg,
        ViewportMode::Illustration => theme.colors.viewport_bg,
    };
    let viewport_frame = Frame::NONE.fill(viewport_bg);
    CentralPanel::default()
        .frame(viewport_frame)
        .show(ctx, |ui| {
            viewport::render_viewport(
                ui,
                theme,
                i18n,
                ViewportContext {
                    camera: state.camera,
                    scene_bounds: state.scene_bounds,
                    parts: state.parts,
                    selected_parts: state.selected_parts,
                    hidden_parts: state.hidden_parts,
                    part_offsets: state.part_offsets,
                    interaction: state.interaction,
                    viewport_mode: state.viewport_mode,
                    orient_mode: state.orient_mode,
                    callout_mode: state.callout_mode,
                    orient_face_click: &mut actions.orient_face_click,
                    add_callout_click: &mut actions.add_callout_click,
                    callouts: active_callouts,
                    fit_requested: actions.fit_view,
                    dirty: &mut state.project.dirty,
                },
            );
        });

    actions
}

fn handle_global_shortcuts(ctx: &Context, actions: &mut UiActions) {
    let wants_text = ctx.wants_keyboard_input();
    ctx.input(|i| {
        if i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(Key::S) {
            actions.save_project_as = true;
        } else if i.modifiers.ctrl && i.key_pressed(Key::S) {
            actions.save_project = true;
        } else if i.modifiers.ctrl && i.key_pressed(Key::O) {
            actions.open_project = true;
        } else if !wants_text && i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(Key::Z) {
            actions.redo = true;
        } else if !wants_text && i.modifiers.ctrl && i.key_pressed(Key::Z) {
            actions.undo = true;
        } else if !wants_text && i.modifiers.ctrl && i.key_pressed(Key::Y) {
            actions.redo = true;
        }
    });
}

fn panel_frame(theme: &Theme) -> Frame {
    Frame::NONE
        .fill(theme.colors.bg_panel)
        .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
        .inner_margin(Margin::same(theme.spacing.sm as i8))
}

#[allow(clippy::too_many_arguments)]
fn render_left_tree_panel(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    root: &AssemblyNode,
    tree_state: &mut TreePanelState,
    selected_parts: &mut Vec<u32>,
    hidden_parts: &mut HashSet<u32>,
    part_count: usize,
    triangle_count: usize,
) {
    SidePanel::left("assembly_tree_panel")
        .default_width(theme.spacing.left_panel_width)
        .width_range(200.0..=420.0)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            tree_panel::render_tree_panel(
                ui,
                theme,
                i18n,
                root,
                tree_state,
                selected_parts,
                hidden_parts,
                part_count,
                triangle_count,
            );
        });
}

#[allow(clippy::too_many_arguments)]
fn render_right_inspector_panel(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    metadata: &mut ProjectMetadata,
    step: Option<&mut AssemblyStep>,
    step_dirty: bool,
    selected_parts: &[u32],
    part_offsets: &mut HashMap<u32, PartOffset>,
    dirty: &mut bool,
    actions: &mut UiActions,
) {
    SidePanel::right("step_inspector_panel")
        .default_width(theme.spacing.right_panel_width)
        .width_range(220.0..=420.0)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            if inspector::render_inspector(
                ui,
                theme,
                i18n,
                metadata,
                step,
                step_dirty,
                selected_parts,
                part_offsets,
                dirty,
            ) {
                actions.update_step_state = true;
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn render_bottom_timeline_panel(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    steps: &[AssemblyStep],
    active_idx: usize,
    step_dirty: bool,
    thumbnails: &HashMap<u64, TextureHandle>,
    actions: &mut UiActions,
) {
    TopBottomPanel::bottom("step_timeline_panel")
        .exact_height(theme.spacing.bottom_panel_height)
        .frame(panel_frame(theme))
        .show(ctx, |ui| {
            let action = timeline::render_timeline(
                ui, theme, i18n, steps, active_idx, step_dirty, thumbnails,
            );
            if action != TimelineAction::None {
                actions.timeline_action = Some(action);
            }
        });
}

fn render_exit_prompt(ctx: &Context, theme: &Theme, i18n: &I18n, actions: &mut UiActions) {
    egui::Window::new(i18n.t("exit_prompt.title"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .frame(
            Frame::NONE
                .fill(theme.colors.bg_panel)
                .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
                .corner_radius(theme.rounding.lg)
                .shadow(theme.shadows.popup)
                .inner_margin(Margin::same(theme.spacing.lg as i8)),
        )
        .show(ctx, |ui| {
            ui.label(RichText::new(i18n.t("exit_prompt.message")).color(theme.colors.text_primary));
            ui.add_space(theme.spacing.md);
            ui.horizontal(|ui| {
                let save_btn = egui::Button::new(
                    RichText::new(i18n.t("exit_prompt.save_and_exit"))
                        .color(theme.colors.text_primary),
                )
                .fill(theme.colors.accent_primary);
                if ui.add(save_btn).clicked() {
                    actions.exit_prompt_action = Some(ExitPromptAction::SaveAndExit);
                }
                let discard_btn = egui::Button::new(
                    RichText::new(i18n.t("exit_prompt.discard")).color(theme.colors.accent_danger),
                );
                if ui.add(discard_btn).clicked() {
                    actions.exit_prompt_action = Some(ExitPromptAction::Discard);
                }
                if ui.button(i18n.t("exit_prompt.cancel")).clicked() {
                    actions.exit_prompt_action = Some(ExitPromptAction::Cancel);
                }
            });
        });
}
