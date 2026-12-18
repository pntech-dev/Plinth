//! GPU rendering subsystem (`wgpu` state, WGSL shaders, camera math, picking, offscreen export).

pub mod camera;
pub mod culling;
pub mod gizmo;
pub mod instancing;
pub mod mesh;
pub mod offscreen;
mod offscreen_io;
pub mod orient;
pub mod picking;
pub mod pipeline;
pub mod pipeline_builders;
pub mod section_cap;

use crate::ui::theme::ThemeColors;

/// Interactive 3D viewport display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewportMode {
    #[default]
    Shaded,
    Illustration,
}

/// Linear RGBA palette uploaded to the GPU uniform buffer from `ThemeColors`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportPalette {
    pub viewport_bg: [f32; 4],
    pub part_lit: [f32; 4],
    pub part_shaded: [f32; 4],
    pub edge_line: [f32; 4],
    pub part_highlight: [f32; 4],
}

impl ViewportPalette {
    /// Builds a GPU palette for the given [`ViewportMode`] from `ThemeColors`.
    #[must_use]
    pub fn from_theme(colors: &ThemeColors, mode: ViewportMode) -> Self {
        match mode {
            ViewportMode::Shaded => Self {
                viewport_bg: colors.editor_bg.to_normalized_gamma_f32(),
                part_lit: colors.editor_part_lit.to_normalized_gamma_f32(),
                part_shaded: colors.editor_part_shaded.to_normalized_gamma_f32(),
                edge_line: colors.editor_edge.to_normalized_gamma_f32(),
                part_highlight: colors.part_highlight.to_normalized_gamma_f32(),
            },
            ViewportMode::Illustration => Self {
                viewport_bg: colors.viewport_bg.to_normalized_gamma_f32(),
                part_lit: colors.part_lit.to_normalized_gamma_f32(),
                part_shaded: colors.part_shaded.to_normalized_gamma_f32(),
                edge_line: colors.edge_line.to_normalized_gamma_f32(),
                part_highlight: colors.part_highlight.to_normalized_gamma_f32(),
            },
        }
    }
}

impl From<&ThemeColors> for ViewportPalette {
    fn from(colors: &ThemeColors) -> Self {
        Self::from_theme(colors, ViewportMode::Illustration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::Theme;

    #[test]
    fn palette_syncs_from_theme_colors() {
        let theme = Theme::default();
        let palette = ViewportPalette::from(&theme.colors);
        assert_eq!(palette.viewport_bg, [1.0, 1.0, 1.0, 1.0]);
    }
}
