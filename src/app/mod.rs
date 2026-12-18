//! Top-level application state coordinating UI, project state, and subsystems.

mod history;
mod steps;
mod tasks;

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;

use history::{EditorSnapshot, HistoryStack};

use crate::cad::importer::{CadImportEvent, CadImportProgress};
use crate::cad::{self, AssemblyNode};
use crate::export::ExportEvent;
use crate::i18n::{I18n, Language};
use crate::project::{PartOffset, Project};
use crate::render::camera::OrbitCamera;
use crate::render::mesh::{SceneMesh, build_test_assembly};
use crate::render::offscreen::OffscreenStepRenderer;
use crate::render::{ViewportMode, ViewportPalette, pipeline};
use crate::ui::theme::Theme;
use crate::ui::tree_panel::TreePanelState;
use crate::ui::viewport::ViewportInteraction;
use crate::ui::{self, ExitPromptAction, WorkspaceState};
use crate::updater::{self, UpdateStatus};

pub(super) const THUMB_WIDTH: u32 = 256;
pub(super) const THUMB_HEIGHT: u32 = 144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PendingDiscardAction {
    Exit,
    OpenProject,
    NewStep,
}

/// Main `eframe::App` state for Plinth.
pub struct PlinthApp {
    pub(super) theme: Theme,
    pub(super) i18n: I18n,
    pub(super) project: Project,
    pub(super) active_step_idx: usize,
    pub(super) assembly_root: AssemblyNode,
    pub(super) tree_state: TreePanelState,
    pub(super) camera: OrbitCamera,
    pub(super) scene_mesh: SceneMesh,
    pub(super) selected_parts: Vec<u32>,
    pub(super) hidden_parts: HashSet<u32>,
    pub(super) part_offsets: HashMap<u32, PartOffset>,
    pub(super) viewport_interaction: ViewportInteraction,
    pub(super) import_rx: Option<Receiver<CadImportEvent>>,
    pub(super) import_progress: Option<CadImportProgress>,
    pub(super) import_is_new_project: bool,
    pub(super) export_rx: Option<Receiver<ExportEvent>>,
    pub(super) update_check_rx: Option<Receiver<UpdateStatus>>,
    pub(super) update_install_rx: Option<Receiver<anyhow::Result<()>>>,
    pub(super) status_message: Option<String>,
    pub(super) update_status: UpdateStatus,
    pub(super) did_maximize_on_start: bool,
    pub(super) step_thumbnails: HashMap<u64, egui::TextureHandle>,
    pub(super) detail_textures: HashMap<u64, egui::TextureHandle>,
    pub(super) thumb_renderer: Option<OffscreenStepRenderer>,
    pub(super) detail_renderer: Option<OffscreenStepRenderer>,
    pub(super) thumb_dirty: bool,
    pub(super) pending_discard: Option<PendingDiscardAction>,
    pub(super) allow_close: bool,
    pub(super) last_window_title: String,
    pub(super) history: HistoryStack,
    pub(super) viewport_mode: ViewportMode,
    pub(super) orient_mode: bool,
    pub(super) callout_mode: bool,
}

impl PlinthApp {
    /// Initializes application state, applies global theme tokens, and uploads initial GPU mesh.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let theme = Theme::default();
        theme.apply(&cc.egui_ctx);

        let scene_mesh = build_test_assembly();
        let mut thumb_renderer = None;
        if let Some(render_state) = &cc.wgpu_render_state {
            pipeline::init_renderer(render_state, &scene_mesh);
            thumb_renderer = Some(OffscreenStepRenderer::new(
                render_state.device.clone(),
                render_state.queue.clone(),
                &scene_mesh,
                ViewportPalette::from(&theme.colors),
                THUMB_WIDTH,
                THUMB_HEIGHT,
            ));
        }

        let mut camera = OrbitCamera::default();
        camera.fit_to_bounds(scene_mesh.bounds, 16.0 / 9.0);

        let mut project = Project::default();
        if let Some(first_step) = project.steps.first_mut() {
            first_step.camera = steps::camera_to_state(&camera);
        }

        let update_check_rx = Some(updater::spawn_update_check(cc.egui_ctx.clone()));

        Self {
            theme,
            i18n: I18n::new(Language::En),
            project,
            active_step_idx: 0,
            assembly_root: cad::build_test_tree(),
            tree_state: TreePanelState::default(),
            camera,
            scene_mesh,
            selected_parts: Vec::new(),
            hidden_parts: HashSet::new(),
            part_offsets: HashMap::new(),
            viewport_interaction: ViewportInteraction::default(),
            import_rx: None,
            import_progress: None,
            import_is_new_project: false,
            export_rx: None,
            update_check_rx,
            update_install_rx: None,
            status_message: None,
            update_status: UpdateStatus::Checking,
            did_maximize_on_start: false,
            step_thumbnails: HashMap::new(),
            detail_textures: HashMap::new(),
            thumb_renderer,
            detail_renderer: None,
            thumb_dirty: false,
            pending_discard: None,
            allow_close: false,
            last_window_title: String::new(),
            history: HistoryStack::default(),
            viewport_mode: ViewportMode::Shaded,
            orient_mode: false,
            callout_mode: false,
        }
    }

    fn capture_snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            steps: self.project.steps.clone(),
            active_step_idx: self.active_step_idx,
            hidden_parts: self.hidden_parts.clone(),
            part_offsets: self.part_offsets.clone(),
            selected_parts: self.selected_parts.clone(),
        }
    }

    fn restore_snapshot(&mut self, snap: EditorSnapshot, ctx: &egui::Context) {
        self.project.steps = snap.steps;
        self.active_step_idx = snap
            .active_step_idx
            .min(self.project.steps.len().saturating_sub(1));
        self.hidden_parts = snap.hidden_parts;
        self.part_offsets = snap.part_offsets;
        self.selected_parts = snap.selected_parts;
        self.project.dirty = true;
        self.detail_textures.clear();
        self.viewport_interaction.mark_parts_dirty();
        self.render_thumbnail_for_step(self.active_step_idx, ctx);
    }

    fn sync_window_state(&mut self, ctx: &egui::Context) {
        if !self.did_maximize_on_start {
            self.did_maximize_on_start = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }

        if ctx.input(|i| i.viewport().close_requested()) && self.project.dirty && !self.allow_close
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_discard = Some(PendingDiscardAction::Exit);
        }

        let title = if self.project.dirty {
            format!("Plinth — {} *", self.project.display_name())
        } else {
            format!("Plinth — {}", self.project.display_name())
        };
        if title != self.last_window_title {
            self.last_window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }

    fn apply_ui_actions(
        &mut self,
        actions: ui::UiActions,
        ctx: &egui::Context,
        frame: &eframe::Frame,
    ) {
        if actions.toggle_language {
            let next = match self.i18n.language() {
                Language::En => Language::Ru,
                Language::Ru => Language::En,
            };
            self.i18n.set_language(next);
        }
        if actions.toggle_viewport_mode {
            self.viewport_mode = match self.viewport_mode {
                ViewportMode::Shaded => ViewportMode::Illustration,
                ViewportMode::Illustration => ViewportMode::Shaded,
            };
        }
        if actions.toggle_orient_mode {
            self.orient_mode = !self.orient_mode;
            if self.orient_mode {
                self.callout_mode = false;
            }
        }
        if actions.toggle_callout_mode {
            self.callout_mode = !self.callout_mode;
            if self.callout_mode {
                self.orient_mode = false;
            }
        }
        if let Some((cursor, rect_min, rect_size)) = actions.orient_face_click {
            self.apply_orient_face_at(cursor, rect_min, rect_size, frame);
            self.orient_mode = false;
        }
        if let Some((cursor, rect_min, rect_size)) = actions.add_callout_click {
            self.add_callout_at(cursor, rect_min, rect_size);
            self.callout_mode = false;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.orient_mode = false;
            self.callout_mode = false;
        }
        self.handle_section_actions(&actions);
        if let Some(exit_action) = actions.exit_prompt_action {
            self.resolve_discard_prompt(exit_action, ctx);
        }
        if let Some(tl) = actions.timeline_action {
            self.handle_timeline_action(tl);
        }
        if actions.new_step {
            if self.project.dirty {
                self.pending_discard = Some(PendingDiscardAction::NewStep);
            } else {
                self.handle_new_step(ctx);
            }
        }
        if actions.open_project {
            if self.project.dirty {
                self.pending_discard = Some(PendingDiscardAction::OpenProject);
            } else {
                self.handle_open_project(ctx);
            }
        }
        if actions.save_project {
            self.handle_save_project(false);
        } else if actions.save_project_as {
            self.handle_save_project(true);
        }
        if actions.export_pdf {
            self.handle_export_pdf(ctx, frame);
        }
        if actions.check_updates && self.update_check_rx.is_none() {
            self.update_status = UpdateStatus::Checking;
            self.update_check_rx = Some(updater::spawn_update_check(ctx.clone()));
        }
        if actions.install_update
            && self.update_install_rx.is_none()
            && let UpdateStatus::Available {
                asset_url: Some(url),
                ..
            } = &self.update_status
        {
            self.status_message = Some(String::from("Downloading update..."));
            self.update_install_rx = Some(updater::spawn_install_update(url.clone(), ctx.clone()));
        }
    }

    fn resolve_discard_prompt(&mut self, action: ExitPromptAction, ctx: &egui::Context) {
        let pending = self.pending_discard;
        let proceed = match action {
            ExitPromptAction::SaveAndExit => {
                self.handle_save_project(false);
                !self.project.dirty
            }
            ExitPromptAction::Discard => true,
            ExitPromptAction::Cancel => false,
        };
        self.pending_discard = None;
        if proceed && let Some(target) = pending {
            match target {
                PendingDiscardAction::Exit => {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                PendingDiscardAction::OpenProject => self.handle_open_project(ctx),
                PendingDiscardAction::NewStep => self.handle_new_step(ctx),
            }
        }
    }
}

impl eframe::App for PlinthApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.sync_window_state(ctx);
        self.poll_background_tasks(frame);
        self.sync_step_previews(ctx, frame);

        let prev_selection = self.selected_parts.clone();
        let prev_hidden = self.hidden_parts.clone();
        let prev_offsets = self.part_offsets.clone();
        let step_dirty = false;
        let before_snap = self.capture_snapshot();
        let is_coalescing = ctx.input(|i| i.pointer.any_down()) || ctx.wants_keyboard_input();

        let actions = ui::render_workspace(
            ctx,
            &self.theme,
            &self.i18n,
            WorkspaceState {
                project: &mut self.project,
                active_step_idx: self.active_step_idx,
                step_dirty,
                assembly_root: &self.assembly_root,
                tree_state: &mut self.tree_state,
                camera: &mut self.camera,
                scene_bounds: self.scene_mesh.bounds,
                parts: &self.scene_mesh.parts,
                triangle_count: self.scene_mesh.indices.len() / 3,
                selected_parts: &mut self.selected_parts,
                hidden_parts: &mut self.hidden_parts,
                part_offsets: &mut self.part_offsets,
                interaction: &mut self.viewport_interaction,
                thumbnails: &self.step_thumbnails,
                detail_textures: &self.detail_textures,
                can_undo: self.history.can_undo(),
                can_redo: self.history.can_redo(),
                viewport_mode: self.viewport_mode,
                orient_mode: self.orient_mode,
                callout_mode: self.callout_mode,
                import_progress: self.import_progress.as_ref(),
                show_exit_prompt: self.pending_discard.is_some(),
                update_status: &self.update_status,
                status_message: self.status_message.as_deref(),
            },
        );

        if self.selected_parts != prev_selection
            || self.hidden_parts != prev_hidden
            || self.part_offsets != prev_offsets
        {
            self.viewport_interaction.mark_parts_dirty();
        }

        if self.selected_parts != prev_selection && !self.tree_state.selection_from_tree {
            for &id in &self.selected_parts {
                cad::expand_ancestors_for_part(
                    &self.assembly_root,
                    id,
                    &mut self.tree_state.expanded_nodes,
                );
            }
            self.tree_state.scroll_to_part = self.selected_parts.last().copied();
        }
        self.tree_state.selection_from_tree = false;

        let undo_req = actions.undo;
        let redo_req = actions.redo;
        let is_step_select = matches!(
            actions.timeline_action,
            Some(ui::timeline::TimelineAction::Select(_))
        );

        self.apply_ui_actions(actions, ctx, frame);

        if undo_req {
            if let Some(prev) = self.history.undo(self.capture_snapshot()) {
                self.restore_snapshot(prev, ctx);
            }
        } else if redo_req {
            if let Some(next) = self.history.redo(self.capture_snapshot()) {
                self.restore_snapshot(next, ctx);
            }
        } else if is_step_select {
            self.history.cancel_coalesce();
        } else {
            self.auto_sync_active_step(is_coalescing, ctx);
            let after_snap = self.capture_snapshot();
            if is_coalescing {
                self.history.begin_coalesce(before_snap);
            } else {
                self.history.end_coalesce(&after_snap);
                self.history.record_if_changed(before_snap, &after_snap);
            }
        }
    }
}
