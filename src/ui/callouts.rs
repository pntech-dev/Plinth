//! Interactive 3D-anchored 2D callouts (GOST plain-line & shelf styles) in the viewport.

use std::collections::{HashMap, HashSet};

use egui::{FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use glam::Vec3;

use crate::project::{CalloutStyle, PartOffset, StepCallout};
use crate::render::ViewportMode;
use crate::render::camera::OrbitCamera;
use crate::render::gizmo;
use crate::ui::theme::Theme;

/// Renders and allows dragging all callouts for the active step.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_and_edit_callouts(
    ui: &Ui,
    theme: &Theme,
    viewport_mode: ViewportMode,
    camera: &OrbitCamera,
    rect: Rect,
    callouts: &mut [StepCallout],
    hidden_parts: &HashSet<u32>,
    part_offsets: &HashMap<u32, PartOffset>,
    dirty: &mut bool,
) {
    if callouts.is_empty() {
        return;
    }

    let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
    let view_proj = camera.view_proj_matrix(aspect);
    let rect_min = [rect.min.x, rect.min.y];
    let rect_size = [rect.width(), rect.height()];
    let painter = ui.painter().with_clip_rect(rect);

    let base_color = match viewport_mode {
        ViewportMode::Illustration => theme.colors.edge_line,
        ViewportMode::Shaded => theme.colors.text_primary,
    };

    for callout in callouts.iter_mut() {
        if callout
            .part_id
            .is_some_and(|pid| hidden_parts.contains(&pid))
        {
            continue;
        }
        let off = callout
            .part_id
            .and_then(|pid| part_offsets.get(&pid).copied())
            .unwrap_or_default();
        let anchor_world = Vec3::from(callout.anchor) + Vec3::new(off.dx, off.dy, off.dz);
        let Some(p0) = gizmo::project_point(anchor_world, view_proj, rect_min, rect_size) else {
            continue;
        };

        let anchor_pos = Pos2::new(p0[0], p0[1]);
        let elbow_pos = Pos2::new(
            (anchor_pos.x + callout.label_offset_norm[0] * rect.width())
                .clamp(rect.min.x + 24.0, rect.max.x - 24.0),
            (anchor_pos.y + callout.label_offset_norm[1] * rect.height())
                .clamp(rect.min.y + 18.0, rect.max.y - 12.0),
        );

        let galley =
            painter.layout_no_wrap(callout.text.clone(), FontId::proportional(17.0), base_color);
        let text_w = galley.size().x.max(28.0);
        let text_h = galley.size().y;
        let go_right = elbow_pos.x >= anchor_pos.x;

        let (hit_rect, text_pos, shelf_end) = match callout.style {
            CalloutStyle::Plain => {
                let gap = 6.0_f32;
                let tx = if go_right {
                    elbow_pos.x + gap
                } else {
                    elbow_pos.x - gap - text_w
                };
                let tp = Pos2::new(tx, elbow_pos.y - text_h * 0.5);
                let hr =
                    Rect::from_min_size(tp - vec2(6.0, 4.0), vec2(text_w + 12.0, text_h + 8.0));
                (hr, tp, None)
            }
            CalloutStyle::Shelf => {
                let shelf_len = text_w + 14.0;
                let end_x = if go_right {
                    elbow_pos.x + shelf_len
                } else {
                    elbow_pos.x - shelf_len
                };
                let se = Pos2::new(end_x, elbow_pos.y);
                let tx = elbow_pos.x.min(end_x) + 7.0;
                let tp = Pos2::new(tx, elbow_pos.y - text_h - 3.0);
                let hr = Rect::from_min_size(
                    Pos2::new(elbow_pos.x.min(end_x), elbow_pos.y - text_h - 6.0),
                    vec2(shelf_len, text_h + 12.0),
                );
                (hr, tp, Some(se))
            }
        };

        let id = egui::Id::new(("callout_badge", callout.id));
        let resp = ui.interact(hit_rect, id, Sense::drag());
        if resp.dragged() {
            let delta = resp.drag_delta();
            callout.label_offset_norm[0] =
                (callout.label_offset_norm[0] + delta.x / rect.width().max(1.0)).clamp(-0.9, 0.9);
            callout.label_offset_norm[1] =
                (callout.label_offset_norm[1] + delta.y / rect.height().max(1.0)).clamp(-0.9, 0.9);
            *dirty = true;
        }

        let active_col = if resp.hovered() || resp.dragged() {
            theme.colors.accent_primary
        } else {
            base_color
        };

        painter.line_segment([anchor_pos, elbow_pos], Stroke::new(1.75_f32, active_col));
        if let Some(se) = shelf_end {
            painter.line_segment([elbow_pos, se], Stroke::new(1.75_f32, active_col));
        }
        painter.circle_filled(anchor_pos, 4.5, active_col);

        let text_galley =
            painter.layout_no_wrap(callout.text.clone(), FontId::proportional(17.0), active_col);
        painter.galley(text_pos, text_galley, active_col);
    }
}
