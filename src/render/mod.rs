//! GPU rendering subsystem (`wgpu` state, WGSL shaders, camera math, picking, offscreen export).

use glam::{Mat4, Vec3};

use crate::ui::theme::ThemeColors;

/// Linear RGBA palette uploaded to the GPU uniform buffer from `ThemeColors`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportPalette {
    pub viewport_bg: [f32; 4],
    pub part_lit: [f32; 4],
    pub part_shaded: [f32; 4],
    pub edge_line: [f32; 4],
    pub part_highlight: [f32; 4],
}

/// Computes a right-handed look-at view matrix for the orbital camera.
#[allow(dead_code)]
#[must_use]
pub fn look_at_rh(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Mat4 {
    Mat4::look_at_rh(Vec3::from(eye), Vec3::from(target), Vec3::from(up))
}

impl From<&ThemeColors> for ViewportPalette {
    fn from(colors: &ThemeColors) -> Self {
        Self {
            viewport_bg: colors.viewport_bg.to_normalized_gamma_f32(),
            part_lit: colors.part_lit.to_normalized_gamma_f32(),
            part_shaded: colors.part_shaded.to_normalized_gamma_f32(),
            edge_line: colors.edge_line.to_normalized_gamma_f32(),
            part_highlight: colors.part_highlight.to_normalized_gamma_f32(),
        }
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
