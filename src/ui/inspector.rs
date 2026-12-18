//! Right-hand Step Inspector panel: step metadata and selected part offsets.

use std::collections::HashMap;

use egui::{DragValue, RichText, TextEdit, Ui};

use crate::i18n::I18n;
use crate::project::{AssemblyStep, PartOffset, ProjectMetadata};
use crate::ui::section_ui::{self, SectionUiActions};
use crate::ui::theme::{Theme, section_header};

/// Actions emitted by [`render_inspector`].
#[derive(Debug, Default)]
pub struct InspectorOutput {
    pub update_step_state: bool,
    pub section: SectionUiActions,
}

/// Renders the Step Inspector panel contents.
#[allow(clippy::too_many_arguments)]
pub fn render_inspector(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    metadata: &mut ProjectMetadata,
    step: Option<&mut AssemblyStep>,
    step_dirty: bool,
    selected_parts: &[u32],
    part_offsets: &mut HashMap<u32, PartOffset>,
    dirty: &mut bool,
) -> InspectorOutput {
    let mut out = InspectorOutput::default();

    section_header(ui, theme, i18n.t("inspector.project_section"));
    ui.add_space(theme.spacing.xs);
    ui.label(RichText::new(i18n.t("inspector.product_title")).color(theme.colors.text_secondary));
    if ui
        .add(TextEdit::singleline(&mut metadata.title).desired_width(f32::INFINITY))
        .changed()
    {
        *dirty = true;
    }
    ui.add_space(theme.spacing.xs);
    ui.label(RichText::new(i18n.t("inspector.author")).color(theme.colors.text_secondary));
    if ui
        .add(TextEdit::singleline(&mut metadata.author).desired_width(f32::INFINITY))
        .changed()
    {
        *dirty = true;
    }

    ui.add_space(theme.spacing.md);
    ui.separator();
    ui.add_space(theme.spacing.sm);

    section_header(ui, theme, i18n.t("panels.step_inspector"));
    ui.separator();

    if let Some(active_step) = step {
        ui.label(RichText::new(i18n.t("inspector.step_title")).color(theme.colors.text_secondary));
        if ui
            .add(TextEdit::singleline(&mut active_step.title).desired_width(f32::INFINITY))
            .changed()
        {
            *dirty = true;
        }

        ui.add_space(theme.spacing.sm);
        ui.label(
            RichText::new(i18n.t("inspector.instructions")).color(theme.colors.text_secondary),
        );
        if ui
            .add_sized(
                [ui.available_width(), theme.spacing.instructions_height],
                TextEdit::multiline(&mut active_step.instructions),
            )
            .changed()
        {
            *dirty = true;
        }

        ui.add_space(theme.spacing.sm);
        let btn_label = if step_dirty {
            format!("{} *", i18n.t("inspector.update_step"))
        } else {
            String::from(i18n.t("inspector.update_step"))
        };
        let btn_fill = theme.colors.accent_primary;
        let update_btn =
            egui::Button::new(RichText::new(btn_label).color(theme.colors.text_primary))
                .fill(btn_fill);
        if ui
            .add_sized([ui.available_width(), 0.0], update_btn)
            .clicked()
        {
            out.update_step_state = true;
        }

        if !active_step.detail_views.is_empty() {
            ui.add_space(theme.spacing.md);
            ui.separator();
            ui.add_space(theme.spacing.sm);
            out.section = section_ui::render_detail_views_list(ui, theme, i18n, active_step, dirty);
        }

        ui.add_space(theme.spacing.md);
        ui.separator();
        ui.add_space(theme.spacing.sm);
        render_callouts_section(ui, theme, i18n, &mut active_step.callouts, dirty);
    }

    if !selected_parts.is_empty() {
        ui.add_space(theme.spacing.md);
        ui.separator();
        ui.add_space(theme.spacing.sm);
        render_part_offset_section(ui, theme, i18n, selected_parts, part_offsets, dirty);
    }

    out
}

fn render_part_offset_section(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    selected_parts: &[u32],
    part_offsets: &mut HashMap<u32, PartOffset>,
    dirty: &mut bool,
) {
    section_header(ui, theme, i18n.t("inspector.part_offset"));
    ui.add_space(theme.spacing.xs);

    let primary_id = selected_parts[0];
    let current = part_offsets.get(&primary_id).copied().unwrap_or_default();
    let mut edited = current;

    let mut changed = false;
    egui::Grid::new("part_offset_grid")
        .num_columns(2)
        .spacing([theme.spacing.sm, theme.spacing.xs])
        .show(ui, |ui| {
            changed |= offset_row(ui, theme, "ΔX", &mut edited.dx);
            changed |= offset_row(ui, theme, "ΔY", &mut edited.dy);
            changed |= offset_row(ui, theme, "ΔZ", &mut edited.dz);
        });

    if changed {
        let delta = PartOffset {
            dx: edited.dx - current.dx,
            dy: edited.dy - current.dy,
            dz: edited.dz - current.dz,
        };
        for &id in selected_parts {
            let entry = part_offsets.entry(id).or_default();
            entry.dx += delta.dx;
            entry.dy += delta.dy;
            entry.dz += delta.dz;
        }
        *dirty = true;
    }

    ui.add_space(theme.spacing.sm);
    if ui
        .add_sized(
            [ui.available_width(), 0.0],
            egui::Button::new(i18n.t("inspector.reset_offset")),
        )
        .clicked()
    {
        for &id in selected_parts {
            part_offsets.remove(&id);
        }
        *dirty = true;
    }

    ui.add_space(theme.spacing.xs);
    ui.add(
        egui::Label::new(
            RichText::new(i18n.t("inspector.drag_hint"))
                .size(11.0)
                .color(theme.colors.text_muted),
        )
        .wrap_mode(egui::TextWrapMode::Wrap),
    );
}

fn offset_row(ui: &mut Ui, theme: &Theme, label: &str, value: &mut f32) -> bool {
    ui.label(RichText::new(label).color(theme.colors.text_secondary));
    let changed = ui
        .scope(|ui| {
            ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
            ui.add(
                DragValue::new(value)
                    .speed(1.0)
                    .suffix(" mm")
                    .max_decimals(1),
            )
            .changed()
        })
        .inner;
    ui.end_row();
    changed
}

fn render_callouts_section(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    callouts: &mut Vec<crate::project::StepCallout>,
    dirty: &mut bool,
) {
    section_header(ui, theme, i18n.t("inspector.callouts_section"));
    ui.add_space(theme.spacing.xs);

    if callouts.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(i18n.t("inspector.no_callouts"))
                    .size(11.0)
                    .color(theme.colors.text_muted),
            )
            .wrap_mode(egui::TextWrapMode::Wrap),
        );
        return;
    }

    let mut remove_idx: Option<usize> = None;
    for (idx, callout) in callouts.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let style_key = match callout.style {
                crate::project::CalloutStyle::Plain => "inspector.style_plain",
                crate::project::CalloutStyle::Shelf => "inspector.style_shelf",
            };
            if ui.small_button(i18n.t(style_key)).clicked() {
                callout.style = match callout.style {
                    crate::project::CalloutStyle::Plain => crate::project::CalloutStyle::Shelf,
                    crate::project::CalloutStyle::Shelf => crate::project::CalloutStyle::Plain,
                };
                *dirty = true;
            }
            if ui
                .add(
                    TextEdit::singleline(&mut callout.text)
                        .desired_width((ui.available_width() - 28.0).max(60.0)),
                )
                .changed()
            {
                *dirty = true;
            }
            if ui.small_button("x").clicked() {
                remove_idx = Some(idx);
            }
        });
    }
    if let Some(idx) = remove_idx {
        callouts.remove(idx);
        *dirty = true;
    }
}
