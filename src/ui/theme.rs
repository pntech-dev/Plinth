//! Single source of truth for all visual design tokens (`AGENTS/DESIGN.md`).

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, RichText,
    Shadow, Stroke, TextStyle, Ui, Visuals,
};

/// Color palette tokens synchronized across UI chrome and 3D viewport shaders.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub bg_panel: Color32,
    pub bg_surface: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub backdrop: Color32,
    pub border_subtle: Color32,
    pub border_focus: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent_primary: Color32,
    pub accent_warning: Color32,
    pub accent_danger: Color32,
    pub viewport_bg: Color32,
    pub part_lit: Color32,
    pub part_shaded: Color32,
    pub edge_line: Color32,
    pub editor_bg: Color32,
    pub editor_part_lit: Color32,
    pub editor_part_shaded: Color32,
    pub editor_edge: Color32,
    pub part_highlight: Color32,
    pub gizmo_x: Color32,
    pub gizmo_y: Color32,
    pub gizmo_z: Color32,
}

/// 4px-grid spatial spacing tokens.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct ThemeSpacing {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub tree_indent: f32,
    pub top_bar_height: f32,
    pub left_panel_width: f32,
    pub right_panel_width: f32,
    pub bottom_panel_height: f32,
    pub step_card_width: f32,
    pub step_card_height: f32,
    pub instructions_height: f32,
}

/// Corner radius tokens for technical CAD chrome.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct ThemeRounding {
    pub none: CornerRadius,
    pub sm: CornerRadius,
    pub md: CornerRadius,
    pub lg: CornerRadius,
}

/// Elevation shadow tokens.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct ThemeShadows {
    pub none: Shadow,
    pub overlay: Shadow,
    pub popup: Shadow,
}

/// Central design token container passed to all UI widgets.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub colors: ThemeColors,
    pub spacing: ThemeSpacing,
    pub rounding: ThemeRounding,
    pub shadows: ThemeShadows,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            colors: ThemeColors {
                bg_panel: Color32::from_rgb(0x15, 0x17, 0x1C),
                bg_surface: Color32::from_rgb(0x1E, 0x21, 0x28),
                bg_hover: Color32::from_rgb(0x28, 0x2C, 0x36),
                bg_active: Color32::from_rgb(0x1D, 0x2B, 0x44),
                backdrop: Color32::from_black_alpha(160),
                border_subtle: Color32::from_rgb(0x2A, 0x2E, 0x38),
                border_focus: Color32::from_rgb(0x3B, 0x82, 0xF6),
                text_primary: Color32::from_rgb(0xEC, 0xEF, 0xF4),
                text_secondary: Color32::from_rgb(0xB0, 0xB7, 0xC3),
                text_muted: Color32::from_rgb(0x7D, 0x85, 0x94),
                accent_primary: Color32::from_rgb(0x3B, 0x82, 0xF6),
                accent_warning: Color32::from_rgb(0xF5, 0x9E, 0x0B),
                accent_danger: Color32::from_rgb(0xEF, 0x44, 0x44),
                viewport_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                part_lit: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                part_shaded: Color32::from_rgb(0xD4, 0xD8, 0xDF),
                edge_line: Color32::from_rgb(0x11, 0x13, 0x17),
                editor_bg: Color32::from_rgb(0x1E, 0x21, 0x28),
                editor_part_lit: Color32::from_rgb(0xC6, 0xCD, 0xD8),
                editor_part_shaded: Color32::from_rgb(0x68, 0x71, 0x80),
                editor_edge: Color32::from_rgb(0x15, 0x17, 0x1C),
                part_highlight: Color32::from_rgb(0xFF, 0x8A, 0x3D),
                gizmo_x: Color32::from_rgb(0xEF, 0x44, 0x44),
                gizmo_y: Color32::from_rgb(0x22, 0xC5, 0x5E),
                gizmo_z: Color32::from_rgb(0x3B, 0x82, 0xF6),
            },
            spacing: ThemeSpacing {
                xs: 4.0,
                sm: 8.0,
                md: 12.0,
                lg: 16.0,
                tree_indent: 22.0,
                top_bar_height: 38.0,
                left_panel_width: 260.0,
                right_panel_width: 300.0,
                bottom_panel_height: 142.0,
                step_card_width: 156.0,
                step_card_height: 92.0,
                instructions_height: 96.0,
            },
            rounding: ThemeRounding {
                none: CornerRadius::same(0),
                sm: CornerRadius::same(4),
                md: CornerRadius::same(6),
                lg: CornerRadius::same(10),
            },
            shadows: ThemeShadows {
                none: Shadow::NONE,
                overlay: Shadow {
                    offset: [0, 2],
                    blur: 6,
                    spread: 0,
                    color: Color32::from_black_alpha(40),
                },
                popup: Shadow {
                    offset: [0, 4],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_black_alpha(80),
                },
            },
        }
    }
}

impl Theme {
    /// Applies global `egui::Visuals`, typography scales, and system fonts (`Segoe UI` / `Consolas`).
    pub fn apply(&self, ctx: &Context) {
        install_system_fonts(ctx);

        let mut visuals = Visuals::dark();
        visuals.panel_fill = self.colors.bg_panel;
        visuals.window_fill = self.colors.bg_panel;
        visuals.extreme_bg_color = self.colors.bg_surface;
        visuals.faint_bg_color = self.colors.bg_surface;
        visuals.selection.bg_fill = self.colors.bg_active;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.colors.border_focus);

        visuals.widgets.noninteractive.bg_fill = self.colors.bg_panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.colors.border_subtle);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.colors.text_secondary);
        visuals.widgets.noninteractive.corner_radius = self.rounding.md;

        visuals.widgets.inactive.bg_fill = self.colors.bg_surface;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.colors.border_subtle);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.colors.text_primary);
        visuals.widgets.inactive.corner_radius = self.rounding.md;

        visuals.widgets.hovered.bg_fill = self.colors.bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.colors.border_focus);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.colors.text_primary);
        visuals.widgets.hovered.corner_radius = self.rounding.md;

        visuals.widgets.active.bg_fill = self.colors.bg_active;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.colors.accent_primary);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.colors.text_primary);
        visuals.widgets.active.corner_radius = self.rounding.md;

        visuals.window_shadow = self.shadows.none;
        visuals.popup_shadow = self.shadows.popup;
        visuals.slider_trailing_fill = true;

        ctx.set_visuals(visuals);

        ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(self.spacing.sm, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 5.0);
            style.spacing.interact_size.y = 18.0;
            style
                .text_styles
                .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
            style.text_styles.insert(
                TextStyle::Button,
                FontId::new(13.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Small,
                FontId::new(11.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                TextStyle::Monospace,
                FontId::new(12.0, FontFamily::Monospace),
            );
        });
    }
}

/// Renders a standardized 11px SemiBold uppercase section header (`DESIGN.md` §4).
pub fn section_header(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(11.0)
            .strong()
            .color(theme.colors.text_muted),
    );
}

/// Elevated rounded card frame for Inspector sections.
pub fn card_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.colors.bg_panel)
        .stroke(Stroke::new(1.0_f32, theme.colors.border_subtle))
        .corner_radius(theme.rounding.lg)
        .inner_margin(egui::Margin::same(theme.spacing.sm as i8))
}

fn install_system_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert(String::from("segoe_ui"), FontData::from_owned(bytes).into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, String::from("segoe_ui"));
        }
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert(String::from("consolas"), FontData::from_owned(bytes).into());
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, String::from("consolas"));
        }
    }

    ctx.set_fonts(fonts);
}
