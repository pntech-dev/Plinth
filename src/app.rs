//! Top-level application state coordinating UI, project state, and subsystems.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use crate::cad::importer::{self, CadImportEvent, CadImportOutput};
use crate::cad::{self, AssemblyNode};
use crate::export::{self, ExportEvent};
use crate::i18n::{I18n, Language};
use crate::project::{AssemblyStep, CameraState, PartOffset, Project};
use crate::render::ViewportPalette;
use crate::render::camera::OrbitCamera;
use crate::render::mesh::{SceneMesh, build_test_assembly};
use crate::render::offscreen::OffscreenStepRenderer;
use crate::render::pipeline;
use crate::ui::theme::Theme;
use crate::ui::timeline::TimelineAction;
use crate::ui::tree_panel::TreePanelState;
use crate::ui::viewport::ViewportInteraction;
use crate::ui::{self, ExitPromptAction, WorkspaceState};
use crate::updater::{self, UpdateStatus};

const THUMB_WIDTH: u32 = 256;
const THUMB_HEIGHT: u32 = 144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingDiscardAction {
    Exit,
    OpenProject,
    NewStep,
}

/// Main `eframe::App` state for Plinth.
pub struct PlinthApp {
    theme: Theme,
    i18n: I18n,
    project: Project,
    active_step_idx: usize,
    assembly_root: AssemblyNode,
    tree_state: TreePanelState,
    camera: OrbitCamera,
    scene_mesh: SceneMesh,
    selected_parts: Vec<u32>,
    hidden_parts: HashSet<u32>,
    part_offsets: HashMap<u32, PartOffset>,
    viewport_interaction: ViewportInteraction,
    import_rx: Option<Receiver<CadImportEvent>>,
    import_is_new_project: bool,
    export_rx: Option<Receiver<ExportEvent>>,
    update_check_rx: Option<Receiver<UpdateStatus>>,
    update_install_rx: Option<Receiver<anyhow::Result<()>>>,
    status_message: Option<String>,
    update_status: UpdateStatus,
    did_maximize_on_start: bool,
    step_thumbnails: HashMap<u64, egui::TextureHandle>,
    thumb_renderer: Option<OffscreenStepRenderer>,
    pending_discard: Option<PendingDiscardAction>,
    allow_close: bool,
    last_window_title: String,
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
            first_step.camera = camera_to_state(&camera);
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
            import_is_new_project: false,
            export_rx: None,
            update_check_rx,
            update_install_rx: None,
            status_message: None,
            update_status: UpdateStatus::Checking,
            did_maximize_on_start: false,
            step_thumbnails: HashMap::new(),
            thumb_renderer,
            pending_discard: None,
            allow_close: false,
            last_window_title: String::new(),
        }
    }

    fn ensure_initial_thumbnails(&mut self, ctx: &egui::Context) {
        for idx in 0..self.project.steps.len() {
            let step_id = self.project.steps[idx].id;
            if !self.step_thumbnails.contains_key(&step_id) {
                self.render_thumbnail_for_step(idx, ctx);
            }
        }
    }

    fn render_thumbnail_for_step(&mut self, idx: usize, ctx: &egui::Context) {
        let Some(renderer) = &self.thumb_renderer else {
            return;
        };
        let Some(step) = self.project.steps.get(idx) else {
            return;
        };
        if let Ok(rgba) = renderer.render_step_to_rgba(step, &self.scene_mesh.parts) {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [THUMB_WIDTH as usize, THUMB_HEIGHT as usize],
                &rgba,
            );
            let tex = ctx.load_texture(
                format!("step_thumb_{}", step.id),
                img,
                egui::TextureOptions::LINEAR,
            );
            self.step_thumbnails.insert(step.id, tex);
        }
    }

    fn rebuild_thumb_renderer(&mut self, frame: &eframe::Frame) {
        if let Some(render_state) = frame.wgpu_render_state() {
            self.thumb_renderer = Some(OffscreenStepRenderer::new(
                render_state.device.clone(),
                render_state.queue.clone(),
                &self.scene_mesh,
                ViewportPalette::from(&self.theme.colors),
                THUMB_WIDTH,
                THUMB_HEIGHT,
            ));
            self.step_thumbnails.clear();
        }
    }

    fn is_active_step_dirty(&self) -> bool {
        let Some(step) = self.project.steps.get(self.active_step_idx) else {
            return false;
        };
        let cam_now = camera_to_state(&self.camera);
        let cam_changed = (cam_now.eye[0] - step.camera.eye[0]).abs() > 1e-2
            || (cam_now.eye[1] - step.camera.eye[1]).abs() > 1e-2
            || (cam_now.eye[2] - step.camera.eye[2]).abs() > 1e-2
            || (cam_now.target[0] - step.camera.target[0]).abs() > 1e-2
            || (cam_now.target[1] - step.camera.target[1]).abs() > 1e-2
            || (cam_now.target[2] - step.camera.target[2]).abs() > 1e-2;

        let mut hidden_sorted: Vec<u32> = self.hidden_parts.iter().copied().collect();
        hidden_sorted.sort_unstable();
        let mut step_hidden_sorted = step.hidden_part_ids.clone();
        step_hidden_sorted.sort_unstable();

        cam_changed
            || hidden_sorted != step_hidden_sorted
            || self.part_offsets != step.part_offsets
            || self.selected_parts != step.highlighted_part_ids
    }

    fn commit_active_step(&mut self, ctx: &egui::Context) {
        if let Some(step) = self.project.steps.get_mut(self.active_step_idx) {
            step.camera = camera_to_state(&self.camera);
            step.hidden_part_ids = self.hidden_parts.iter().copied().collect();
            step.hidden_part_ids.sort_unstable();
            step.highlighted_part_ids = self.selected_parts.clone();
            step.part_offsets = self.part_offsets.clone();
            self.project.dirty = true;
        }
        self.render_thumbnail_for_step(self.active_step_idx, ctx);
    }

    fn load_step(&mut self, idx: usize) {
        if let Some(step) = self.project.steps.get(idx) {
            self.active_step_idx = idx;
            self.camera.set_from_eye_target(
                step.camera.eye,
                step.camera.target,
                step.camera.fov_deg,
            );
            self.hidden_parts = step.hidden_part_ids.iter().copied().collect();
            self.selected_parts = step.highlighted_part_ids.clone();
            self.part_offsets = step.part_offsets.clone();
            self.viewport_interaction.mark_parts_dirty();
        }
    }

    fn handle_timeline_action(&mut self, action: TimelineAction) {
        match action {
            TimelineAction::None => {}
            TimelineAction::Select(idx) => self.load_step(idx),
            TimelineAction::Add => {
                let next_id = self.project.steps.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                let title = format!("Step {:02}", self.project.steps.len() + 1);
                let mut step = AssemblyStep::new(next_id, title);
                step.camera = camera_to_state(&self.camera);
                step.hidden_part_ids = self.hidden_parts.iter().copied().collect();
                step.highlighted_part_ids = self.selected_parts.clone();
                step.part_offsets = self.part_offsets.clone();
                self.project.steps.push(step);
                self.active_step_idx = self.project.steps.len() - 1;
                self.project.dirty = true;
            }
            TimelineAction::Duplicate => {
                if let Some(src) = self.project.steps.get(self.active_step_idx).cloned() {
                    let next_id = self.project.steps.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                    let mut copy = src;
                    copy.id = next_id;
                    copy.title = format!("{} (Copy)", copy.title);
                    let insert_idx = self.active_step_idx + 1;
                    self.project.steps.insert(insert_idx, copy);
                    self.load_step(insert_idx);
                    self.project.dirty = true;
                }
            }
            TimelineAction::MoveLeft if self.active_step_idx > 0 => {
                let idx = self.active_step_idx;
                self.project.steps.swap(idx, idx - 1);
                self.active_step_idx = idx - 1;
                self.project.dirty = true;
            }
            TimelineAction::MoveRight if self.active_step_idx + 1 < self.project.steps.len() => {
                let idx = self.active_step_idx;
                self.project.steps.swap(idx, idx + 1);
                self.active_step_idx = idx + 1;
                self.project.dirty = true;
            }
            TimelineAction::Delete if self.project.steps.len() > 1 => {
                self.project.steps.remove(self.active_step_idx);
                let next_idx = self
                    .active_step_idx
                    .min(self.project.steps.len().saturating_sub(1));
                self.load_step(next_idx);
                self.project.dirty = true;
            }
            TimelineAction::MoveLeft | TimelineAction::MoveRight | TimelineAction::Delete => {}
        }
    }

    fn handle_new_step(&mut self, ctx: &egui::Context) {
        if self.import_rx.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("CAD / Cache", &["step", "stp", "pcache"])
            .pick_file()
        else {
            return;
        };
        self.start_background_import(path, true, ctx);
    }

    fn start_background_import(
        &mut self,
        path: PathBuf,
        is_new_project: bool,
        ctx: &egui::Context,
    ) {
        self.import_is_new_project = is_new_project;
        self.status_message = Some(String::from("Importing CAD..."));
        self.import_rx = Some(importer::spawn_import(path, ctx.clone()));
    }

    fn poll_background_import(&mut self, frame: &eframe::Frame) {
        let Some(rx) = &self.import_rx else {
            return;
        };
        let mut finished: Option<anyhow::Result<CadImportOutput>> = None;
        while let Ok(event) = rx.try_recv() {
            match event {
                CadImportEvent::Status(msg) => self.status_message = Some(msg),
                CadImportEvent::Finished(res) => {
                    finished = Some(*res);
                    break;
                }
            }
        }

        if let Some(result) = finished {
            self.import_rx = None;
            match result {
                Ok(out) => {
                    if let Some(render_state) = frame.wgpu_render_state() {
                        pipeline::upload_scene_mesh(render_state, &out.mesh);
                    }
                    self.assembly_root = out.root;
                    self.tree_state = TreePanelState::default();
                    self.scene_mesh = out.mesh;
                    self.rebuild_thumb_renderer(frame);
                    self.viewport_interaction.mark_parts_dirty();

                    if self.import_is_new_project {
                        let mut project = Project {
                            source_step_path: Some(out.source_path),
                            source_step_sha256: Some(out.source_sha256),
                            dirty: true,
                            ..Project::default()
                        };
                        self.camera
                            .fit_to_bounds(self.scene_mesh.bounds, 16.0 / 9.0);
                        if let Some(step) = project.steps.first_mut() {
                            step.camera = camera_to_state(&self.camera);
                        }
                        self.project = project;
                        self.load_step(0);
                    }

                    self.status_message = Some(if out.loaded_from_cache {
                        String::from("Loaded from .pcache")
                    } else {
                        String::from("STEP imported")
                    });
                }
                Err(err) => {
                    self.status_message = Some(format!("Import failed: {err}"));
                }
            }
        }
    }

    fn handle_export_pdf(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if self.export_rx.is_some() {
            return;
        }
        let Some(render_state) = frame.wgpu_render_state() else {
            self.status_message =
                Some(String::from("Export failed: wgpu render state unavailable"));
            return;
        };
        let Some(output_pdf) = rfd::FileDialog::new()
            .add_filter("PDF Manual", &["pdf"])
            .set_file_name("manual.pdf")
            .save_file()
        else {
            return;
        };

        self.commit_active_step(ctx);
        self.status_message = Some(String::from("Starting PDF export..."));
        let palette = ViewportPalette::from(&self.theme.colors);
        self.export_rx = Some(export::spawn_pdf_export(
            render_state.device.clone(),
            render_state.queue.clone(),
            self.project.clone(),
            self.scene_mesh.clone(),
            palette,
            output_pdf,
            ctx.clone(),
        ));
    }

    fn poll_background_tasks(&mut self, frame: &eframe::Frame) {
        self.poll_background_import(frame);

        if let Some(rx) = &self.export_rx {
            let mut finished = None;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    ExportEvent::Status(msg) => self.status_message = Some(msg),
                    ExportEvent::Finished(res) => {
                        finished = Some(res);
                        break;
                    }
                }
            }
            if let Some(res) = finished {
                self.export_rx = None;
                self.status_message = Some(match res {
                    Ok(path) => format!("PDF exported: {}", path.display()),
                    Err(err) => format!("Export failed: {err}"),
                });
            }
        }

        if let Some(rx) = &self.update_check_rx
            && let Ok(status) = rx.try_recv()
        {
            self.update_check_rx = None;
            self.update_status = status;
        }

        if let Some(rx) = &self.update_install_rx
            && let Ok(res) = rx.try_recv()
        {
            self.update_install_rx = None;
            if let Err(err) = res {
                self.status_message = Some(format!("Update failed: {err}"));
            }
        }
    }

    fn handle_open_project(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Plinth Project", &["plinth"])
            .pick_file()
        else {
            return;
        };
        match Project::load_from_path(&path) {
            Ok(loaded) => {
                let step_path = loaded.source_step_path.clone();
                self.project = loaded;
                self.step_thumbnails.clear();
                self.load_step(0);
                self.status_message = None;
                if let Some(cad_path) = step_path {
                    self.start_background_import(cad_path, false, ctx);
                }
            }
            Err(err) => {
                self.status_message = Some(format!("Open failed: {err}"));
            }
        }
    }

    fn handle_save_project(&mut self, force_dialog: bool) {
        let path = if force_dialog || self.project.file_path.is_none() {
            rfd::FileDialog::new()
                .add_filter("Plinth Project", &["plinth"])
                .set_file_name("assembly.plinth")
                .save_file()
        } else {
            self.project.file_path.clone()
        };

        let Some(target_path) = path else {
            return;
        };
        match self.project.save_to_path(&target_path) {
            Ok(()) => self.status_message = None,
            Err(err) => self.status_message = Some(format!("Save failed: {err}")),
        }
    }
}

impl eframe::App for PlinthApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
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

        self.poll_background_tasks(frame);
        self.ensure_initial_thumbnails(ctx);
        let prev_selection = self.selected_parts.clone();
        let prev_hidden_len = self.hidden_parts.len();
        let prev_dirty = self.project.dirty;
        let step_dirty = self.is_active_step_dirty();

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
                show_exit_prompt: self.pending_discard.is_some(),
                update_status: &self.update_status,
                status_message: self.status_message.as_deref(),
            },
        );

        if self.selected_parts != prev_selection
            || self.hidden_parts.len() != prev_hidden_len
            || self.project.dirty != prev_dirty
        {
            self.viewport_interaction.mark_parts_dirty();
        }

        if self.selected_parts != prev_selection {
            for &id in &self.selected_parts {
                cad::expand_ancestors_for_part(
                    &self.assembly_root,
                    id,
                    &mut self.tree_state.expanded_nodes,
                );
            }
        }

        if actions.toggle_language {
            let next = match self.i18n.language() {
                Language::En => Language::Ru,
                Language::Ru => Language::En,
            };
            self.i18n.set_language(next);
        }
        if actions.update_step_state {
            self.commit_active_step(ctx);
        }
        if let Some(exit_action) = actions.exit_prompt_action {
            let pending = self.pending_discard;
            let proceed = match exit_action {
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
}

fn camera_to_state(camera: &OrbitCamera) -> CameraState {
    CameraState {
        eye: camera.eye().to_array(),
        target: camera.target.to_array(),
        up: [0.0, 1.0, 0.0],
        fov_deg: camera.fov_deg,
    }
}
