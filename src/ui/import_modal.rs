//! Blocking modal progress window for multi-stage CAD/STEP import.

use egui::{Align2, Context, Frame, Margin, Order, ProgressBar, RichText, Sense, Stroke};

use crate::cad::importer::{CadImportProgress, ImportStage};
use crate::i18n::I18n;
use crate::ui::theme::Theme;

/// Renders a full-screen input-blocking backdrop and centered import progress modal.
pub(super) fn render_import_modal(
    ctx: &Context,
    theme: &Theme,
    i18n: &I18n,
    progress: &CadImportProgress,
) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("import_modal_backdrop"))
        .fixed_pos(screen.min)
        .order(Order::Middle)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, theme.colors.backdrop);
        });

    egui::Window::new(i18n.t("import_modal.title"))
        .id(egui::Id::new("import_progress_modal"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .order(Order::Foreground)
        .fixed_size([360.0, 0.0])
        .frame(
            Frame::NONE
                .fill(theme.colors.bg_panel)
                .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
                .corner_radius(theme.rounding.lg)
                .shadow(theme.shadows.popup)
                .inner_margin(Margin::same(theme.spacing.lg as i8)),
        )
        .show(ctx, |ui| {
            let stages = [
                (ImportStage::Hashing, i18n.t("import_modal.step_hashing")),
                (
                    ImportStage::CheckingCache,
                    i18n.t("import_modal.step_cache"),
                ),
                (
                    ImportStage::Tessellating,
                    i18n.t("import_modal.step_tessellating"),
                ),
                (
                    ImportStage::LoadingCache,
                    i18n.t("import_modal.step_loading"),
                ),
            ];

            for (stage, label) in stages {
                let (marker, color) = if stage < progress.stage {
                    ("[+]", theme.colors.gizmo_y)
                } else if stage == progress.stage {
                    ("[>]", theme.colors.accent_primary)
                } else {
                    ("[ ]", theme.colors.text_muted)
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(marker).monospace().color(color));
                    ui.label(RichText::new(label).color(if stage <= progress.stage {
                        theme.colors.text_primary
                    } else {
                        theme.colors.text_muted
                    }));
                });
                ui.add_space(theme.spacing.xs);
            }

            ui.add_space(theme.spacing.sm);
            ui.add(
                ProgressBar::new(progress.fraction)
                    .fill(theme.colors.accent_primary)
                    .show_percentage()
                    .animate(true),
            );
            ui.add_space(theme.spacing.xs);
            ui.label(
                RichText::new(i18n.t("import_modal.please_wait"))
                    .size(11.0)
                    .color(theme.colors.text_muted),
            );
        });
}
