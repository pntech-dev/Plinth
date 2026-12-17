//! Top-level application state coordinating UI, project state, and subsystems.

use std::collections::HashMap;

use crate::i18n::{I18n, Language};
use crate::project::{PartOffset, Project};
use crate::render::camera::OrbitCamera;
use crate::render::mesh::{BoundingBox, PartInfo, build_test_assembly};
use crate::render::pipeline;
use crate::ui::theme::Theme;
use crate::ui::viewport::ViewportInteraction;
use crate::ui::{self, WorkspaceState};
use crate::updater::UpdateStatus;

/// Main `eframe::App` state for Plinth.
pub struct PlinthApp {
    theme: Theme,
    i18n: I18n,
    project: Project,
    camera: OrbitCamera,
    scene_bounds: BoundingBox,
    parts: Vec<PartInfo>,
    selected_parts: Vec<u32>,
    part_offsets: HashMap<u32, PartOffset>,
    viewport_interaction: ViewportInteraction,
    update_status: UpdateStatus,
}

impl PlinthApp {
    /// Initializes application state, applies global theme tokens, and uploads initial GPU mesh.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let theme = Theme::default();
        theme.apply(&cc.egui_ctx);

        let test_mesh = build_test_assembly();
        if let Some(render_state) = &cc.wgpu_render_state {
            pipeline::init_renderer(render_state, &test_mesh);
        }

        let scene_bounds = test_mesh.bounds;
        let parts = test_mesh.parts;

        let mut camera = OrbitCamera::default();
        camera.fit_to_bounds(scene_bounds, 16.0 / 9.0);

        Self {
            theme,
            i18n: I18n::new(Language::En),
            project: Project::default(),
            camera,
            scene_bounds,
            parts,
            selected_parts: Vec::new(),
            part_offsets: HashMap::new(),
            viewport_interaction: ViewportInteraction::default(),
            update_status: UpdateStatus::Idle,
        }
    }
}

impl eframe::App for PlinthApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _ = &self.update_status;
        let actions = ui::render_workspace(
            ctx,
            &self.theme,
            &self.i18n,
            WorkspaceState {
                project: &mut self.project,
                active_step_idx: 0,
                camera: &mut self.camera,
                scene_bounds: self.scene_bounds,
                parts: &self.parts,
                selected_parts: &mut self.selected_parts,
                part_offsets: &mut self.part_offsets,
                interaction: &mut self.viewport_interaction,
            },
        );

        if actions.toggle_language {
            let next = match self.i18n.language() {
                Language::En => Language::Ru,
                Language::Ru => Language::En,
            };
            self.i18n.set_language(next);
        }
    }
}
