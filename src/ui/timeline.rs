//! Bottom Step Timeline panel: step management toolbar and horizontal card strip.

use std::collections::HashMap;

use egui::{Align, Key, Layout, RichText, ScrollArea, Sense, Stroke, TextureHandle, Ui, vec2};

use crate::i18n::I18n;
use crate::project::AssemblyStep;
use crate::ui::theme::{Theme, section_header};

/// Action emitted by the Step Timeline panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineAction {
    None,
    Select(usize),
    Add,
    Duplicate,
    MoveLeft,
    MoveRight,
    Delete,
}

/// Renders the bottom Step Timeline panel and returns any triggered action.
pub fn render_timeline(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    steps: &[AssemblyStep],
    active_idx: usize,
    step_dirty: bool,
    thumbnails: &HashMap<u64, TextureHandle>,
) -> TimelineAction {
    let mut action = TimelineAction::None;

    if !ui.ctx().wants_keyboard_input() {
        if ui.input(|i| i.key_pressed(Key::ArrowLeft)) && active_idx > 0 {
            action = TimelineAction::Select(active_idx - 1);
        } else if ui.input(|i| i.key_pressed(Key::ArrowRight)) && active_idx + 1 < steps.len() {
            action = TimelineAction::Select(active_idx + 1);
        }
    }

    ui.horizontal(|ui| {
        section_header(ui, theme, i18n.t("panels.step_timeline"));
        ui.add_space(theme.spacing.sm);

        if ui.button(i18n.t("timeline.add_step")).clicked() {
            action = TimelineAction::Add;
        }
        if ui.button(i18n.t("timeline.duplicate_step")).clicked() {
            action = TimelineAction::Duplicate;
        }
        if ui
            .add_enabled(active_idx > 0, egui::Button::new("<"))
            .clicked()
        {
            action = TimelineAction::MoveLeft;
        }
        if ui
            .add_enabled(active_idx + 1 < steps.len(), egui::Button::new(">"))
            .clicked()
        {
            action = TimelineAction::MoveRight;
        }

        let delete_btn = egui::Button::new(
            RichText::new(i18n.t("timeline.delete_step")).color(theme.colors.accent_danger),
        );
        if ui.add_enabled(steps.len() > 1, delete_btn).clicked() {
            action = TimelineAction::Delete;
        }
    });

    ui.add_space(theme.spacing.xs);

    ScrollArea::horizontal()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (idx, step) in steps.iter().enumerate() {
                    let is_active = idx == active_idx;
                    let thumb = thumbnails.get(&step.id);
                    if render_step_card(
                        ui,
                        theme,
                        idx,
                        step,
                        is_active,
                        is_active && step_dirty,
                        thumb,
                    ) {
                        action = TimelineAction::Select(idx);
                    }
                    ui.add_space(theme.spacing.xs);
                }
                if render_add_step_card(ui, theme, i18n) {
                    action = TimelineAction::Add;
                }
            });
        });

    action
}

fn render_add_step_card(ui: &mut Ui, theme: &Theme, i18n: &I18n) -> bool {
    let size = vec2(
        theme.spacing.step_card_width,
        theme.spacing.step_card_height,
    );
    let btn = egui::Button::new(
        RichText::new(i18n.t("timeline.add_step"))
            .strong()
            .color(theme.colors.text_secondary),
    )
    .min_size(size)
    .fill(theme.colors.bg_panel)
    .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
    .corner_radius(theme.rounding.lg);
    ui.add(btn).clicked()
}

fn render_step_card(
    ui: &mut Ui,
    theme: &Theme,
    idx: usize,
    step: &AssemblyStep,
    is_active: bool,
    show_dirty_dot: bool,
    thumbnail: Option<&TextureHandle>,
) -> bool {
    let size = vec2(
        theme.spacing.step_card_width,
        theme.spacing.step_card_height,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());

    let fill = if is_active {
        theme.colors.bg_active
    } else if response.hovered() {
        theme.colors.bg_hover
    } else {
        theme.colors.bg_surface
    };

    let stroke = if is_active {
        Stroke::new(2.0_f32, theme.colors.border_focus)
    } else {
        Stroke::new(1.0_f32, theme.colors.border_subtle)
    };

    ui.painter().rect(
        rect,
        theme.rounding.lg,
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );

    let inner_rect = rect.shrink(theme.spacing.xs);
    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    child_ui.set_clip_rect(inner_rect);

    child_ui.horizontal(|ui| {
        let badge_fill = if is_active {
            theme.colors.accent_primary
        } else {
            theme.colors.bg_panel
        };
        egui::Frame::NONE
            .fill(badge_fill)
            .corner_radius(theme.rounding.sm)
            .inner_margin(egui::Margin::symmetric(5, 1))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{:02}", idx + 1))
                        .size(10.5)
                        .strong()
                        .color(theme.colors.text_primary),
                );
            });
        if show_dirty_dot {
            ui.label(RichText::new("●").color(theme.colors.accent_warning));
        }
        ui.label(
            RichText::new(&step.title)
                .color(theme.colors.text_primary)
                .small(),
        );
    });

    if let Some(tex) = thumbnail {
        child_ui.add_space(theme.spacing.xs);
        let avail = child_ui.available_size();
        if avail.x > 4.0 && avail.y > 4.0 {
            child_ui.image(egui::load::SizedTexture::new(tex.id(), avail));
        }
    }

    response.clicked()
}
