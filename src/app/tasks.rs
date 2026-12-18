//! Background tasks (CAD import, PDF export, auto-updater) and project file I/O.

use std::path::PathBuf;

use crate::cad::importer::{self, CadImportEvent, CadImportOutput, CadImportProgress, ImportStage};
use crate::export::{self, ExportEvent};
use crate::project::Project;
use crate::render::ViewportPalette;
use crate::render::pipeline;
use crate::ui::tree_panel::TreePanelState;

use super::PlinthApp;
use super::steps::camera_to_state;

impl PlinthApp {
    pub(super) fn handle_new_step(&mut self, ctx: &egui::Context) {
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

    pub(super) fn start_background_import(
        &mut self,
        path: PathBuf,
        is_new_project: bool,
        ctx: &egui::Context,
    ) {
        self.import_is_new_project = is_new_project;
        self.import_progress = Some(CadImportProgress {
            stage: ImportStage::Hashing,
            fraction: 0.05,
        });
        self.status_message = None;
        self.import_rx = Some(importer::spawn_import(path, ctx.clone()));
    }

    fn poll_background_import(&mut self, frame: &eframe::Frame) {
        let Some(rx) = &self.import_rx else {
            return;
        };
        let mut finished: Option<anyhow::Result<CadImportOutput>> = None;
        while let Ok(event) = rx.try_recv() {
            match event {
                CadImportEvent::Progress(p) => self.import_progress = Some(p),
                CadImportEvent::Finished(res) => {
                    finished = Some(*res);
                    break;
                }
            }
        }

        if let Some(result) = finished {
            self.import_rx = None;
            self.import_progress = None;
            match result {
                Ok(mut out) => {
                    if !self.import_is_new_project {
                        let q = glam::Quat::from_array(self.project.model_rotation);
                        if (q.w - 1.0).abs() > 1e-5
                            || q.x.abs() > 1e-5
                            || q.y.abs() > 1e-5
                            || q.z.abs() > 1e-5
                        {
                            crate::render::orient::rotate_scene_mesh(&mut out.mesh, q);
                        }
                    }
                    if let Some(render_state) = frame.wgpu_render_state() {
                        pipeline::upload_scene_mesh(render_state, &out.mesh);
                    }
                    self.assembly_root = out.root;
                    self.tree_state = TreePanelState::default();
                    self.tree_state.expanded_nodes =
                        std::collections::HashSet::from([self.assembly_root.id]);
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
                        self.history.clear();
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

    pub(super) fn handle_export_pdf(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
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

    pub(super) fn poll_background_tasks(&mut self, frame: &eframe::Frame) {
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

    pub(super) fn handle_open_project(&mut self, ctx: &egui::Context) {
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
                self.history.clear();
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

    pub(super) fn handle_save_project(&mut self, force_dialog: bool) {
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
