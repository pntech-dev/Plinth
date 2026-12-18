//! Step Inspector detail views list & parameters (section cut itself lives in viewport HUD).

use egui::{RichText, TextEdit, Ui};

use crate::i18n::I18n;
use crate::project::AssemblyStep;
use crate::ui::theme::{Theme, section_header};

/// Actions emitted by the detail view list in the inspector.
#[derive(Debug, Default)]
pub struct SectionUiActions {
    pub apply_detail_view: Option<usize>,
    pub update_detail_view: Option<usize>,
    pub invalidate_detail_id: Option<u64>,
}

/// Renders the saved Detail Views list for `step` in the right-hand Inspector.
pub fn render_detail_views_list(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    step: &mut AssemblyStep,
    dirty: &mut bool,
) -> SectionUiActions {
    let mut actions = SectionUiActions::default();
    if step.detail_views.is_empty() {
        return actions;
    }

    section_header(ui, theme, i18n.t("inspector.detail_views_section"));
    ui.add_space(theme.spacing.xs);

    let mut remove_idx: Option<usize> = None;
    for (idx, dv) in step.detail_views.iter_mut().enumerate() {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        remove_idx = Some(idx);
                    }
                    if ui
                        .small_button("📷")
                        .on_hover_text(i18n.t("inspector.detail_update_view"))
                        .clicked()
                    {
                        actions.update_detail_view = Some(idx);
                    }
                    if ui
                        .small_button("⌖")
                        .on_hover_text(i18n.t("inspector.detail_jump"))
                        .clicked()
                    {
                        actions.apply_detail_view = Some(idx);
                    }
                    if ui
                        .add(
                            TextEdit::singleline(&mut dv.title).desired_width(ui.available_width()),
                        )
                        .changed()
                    {
                        *dirty = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n.t("inspector.detail_zoom"))
                        .size(11.0)
                        .color(theme.colors.text_secondary),
                );
                if ui
                    .add(egui::Slider::new(&mut dv.zoom, 1.0..=20.0).fixed_decimals(1))
                    .changed()
                {
                    actions.invalidate_detail_id = Some(dv.id);
                    *dirty = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n.t("inspector.detail_size"))
                        .size(11.0)
                        .color(theme.colors.text_secondary),
                );
                if ui
                    .add(egui::Slider::new(&mut dv.radius_norm, 0.10..=0.28).fixed_decimals(2))
                    .changed()
                {
                    *dirty = true;
                }
            });
        });
    }
    if let Some(idx) = remove_idx {
        let removed = step.detail_views.remove(idx);
        actions.invalidate_detail_id = Some(removed.id);
        *dirty = true;
    }

    actions
}
