//! Top-level application state coordinating UI, project state, and subsystems.

use crate::i18n::{I18n, Language};
use crate::project::Project;
use crate::ui;
use crate::ui::theme::Theme;
use crate::updater::UpdateStatus;

/// Main `eframe::App` state for Plinth.
pub struct PlinthApp {
    theme: Theme,
    i18n: I18n,
    project: Project,
    update_status: UpdateStatus,
}

impl PlinthApp {
    /// Initializes application state and applies global theme tokens.
    #[must_use]
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let theme = Theme::default();
        theme.apply(&cc.egui_ctx);

        Self {
            theme,
            i18n: I18n::new(Language::En),
            project: Project::default(),
            update_status: UpdateStatus::Idle,
        }
    }
}

impl eframe::App for PlinthApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _ = &self.update_status;
        let actions = ui::render_workspace(ctx, &self.theme, &self.i18n, &self.project);
        if actions.toggle_language {
            let next = match self.i18n.language() {
                Language::En => Language::Ru,
                Language::Ru => Language::En,
            };
            self.i18n.set_language(next);
        }
    }
}
