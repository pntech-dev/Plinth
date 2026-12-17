//! Top-level application state coordinating UI, project state, and subsystems.

use crate::i18n::{I18n, Language};
use crate::project::Project;
use crate::render::camera::OrbitCamera;
use crate::render::mesh::{BoundingBox, build_test_assembly};
use crate::render::pipeline;
use crate::ui;
use crate::ui::theme::Theme;
use crate::updater::UpdateStatus;

/// Main `eframe::App` state for Plinth.
pub struct PlinthApp {
    theme: Theme,
    i18n: I18n,
    project: Project,
    camera: OrbitCamera,
    scene_bounds: BoundingBox,
    update_status: UpdateStatus,
}

impl PlinthApp {
    /// Initializes application state, applies global theme tokens, and uploads initial GPU mesh.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let theme = Theme::default();
        theme.apply(&cc.egui_ctx);

        let test_mesh = build_test_assembly();
        let scene_bounds = test_mesh.bounds;

        if let Some(render_state) = &cc.wgpu_render_state {
            pipeline::init_renderer(render_state, &test_mesh);
        }

        let mut camera = OrbitCamera::default();
        camera.fit_to_bounds(scene_bounds, 16.0 / 9.0);

        Self {
            theme,
            i18n: I18n::new(Language::En),
            project: Project::default(),
            camera,
            scene_bounds,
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
            &self.project,
            &mut self.camera,
            self.scene_bounds,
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
