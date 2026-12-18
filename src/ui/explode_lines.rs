//! Dashed assembly trajectory (explode) lines connecting part origins to offset positions.

use std::collections::{HashMap, HashSet};

use egui::{Pos2, Rect, Shape, Stroke, Ui};
use glam::Vec3;

use crate::project::PartOffset;
use crate::render::camera::OrbitCamera;
use crate::render::gizmo;
use crate::render::mesh::PartInfo;
use crate::ui::theme::Theme;

const MIN_OFFSET_MM: f32 = 0.5;
const DASH_LEN_PTS: f32 = 6.0;
const GAP_LEN_PTS: f32 = 4.0;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_explode_lines(
    ui: &Ui,
    theme: &Theme,
    camera: &OrbitCamera,
    rect: Rect,
    parts: &[PartInfo],
    hidden_parts: &HashSet<u32>,
    part_offsets: &HashMap<u32, PartOffset>,
    selected_parts: &[u32],
) {
    if part_offsets.is_empty() {
        return;
    }

    let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
    let view_proj = camera.view_proj_matrix(aspect);
    let rect_min = [rect.min.x, rect.min.y];
    let rect_size = [rect.width(), rect.height()];
    let painter = ui.painter().with_clip_rect(rect);

    for part in parts {
        if hidden_parts.contains(&part.id) {
            continue;
        }
        let Some(off) = part_offsets.get(&part.id) else {
            continue;
        };
        let delta = Vec3::new(off.dx, off.dy, off.dz);
        if delta.length() < MIN_OFFSET_MM {
            continue;
        }

        let Some(p0) = gizmo::project_point(part.center, view_proj, rect_min, rect_size) else {
            continue;
        };
        let Some(p1) = gizmo::project_point(part.center + delta, view_proj, rect_min, rect_size)
        else {
            continue;
        };

        let a = Pos2::new(p0[0], p0[1]);
        let b = Pos2::new(p1[0], p1[1]);
        if a.distance(b) < 2.0 {
            continue;
        }

        let is_selected = selected_parts.contains(&part.id);
        let color = if is_selected {
            theme.colors.part_highlight
        } else {
            theme.colors.text_muted
        };
        let width = if is_selected { 1.75_f32 } else { 1.25_f32 };

        painter.add(Shape::dashed_line(
            &[a, b],
            Stroke::new(width, color),
            DASH_LEN_PTS,
            GAP_LEN_PTS,
        ));
        painter.circle_filled(a, 2.5, color);
    }
}
