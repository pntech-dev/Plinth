//! Modern circular detail / section callout overlays rendered in the 3D viewport.

use std::collections::HashMap;
use std::f32::consts::TAU;

use egui::epaint::{CubicBezierShape, Mesh, Shape, Vertex};
use egui::{Color32, FontId, Id, Pos2, Rect, Sense, Stroke, TextureHandle, Ui, pos2, vec2};
use glam::{Vec3, Vec4};

use crate::i18n::I18n;
use crate::project::SectionDetailView;
use crate::render::camera::OrbitCamera;
use crate::ui::theme::Theme;

#[derive(Debug, Default)]
pub(super) struct DetailViewEvents {
    pub jump_to: Option<usize>,
    pub drag_anchor: Option<super::DetailAnchorDrag>,
    pub invalidate_id: Option<u64>,
}

pub(super) fn draw_section_and_details(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    rect: Rect,
    ctx: &mut super::viewport::ViewportContext<'_>,
) {
    let ev = draw_detail_views(
        ui,
        theme,
        ctx.camera,
        rect,
        ctx.detail_views,
        ctx.detail_textures,
        ctx.dirty,
    );
    if ev.jump_to.is_some() {
        ctx.actions.apply_detail_view = ev.jump_to;
    }
    if ev.drag_anchor.is_some() {
        ctx.actions.drag_detail_anchor = ev.drag_anchor;
    }
    if ev.invalidate_id.is_some() {
        ctx.actions.invalidate_detail_id = ev.invalidate_id;
    }

    if let Some(sec) = ctx.section.as_deref_mut() {
        super::viewport_section_hud::draw_viewport_section_hud(
            ui,
            theme,
            i18n,
            rect,
            ctx.scene_bounds,
            sec,
            ctx.dirty,
            &mut ctx.actions.create_detail_view,
        );
    }
}

/// Renders draggable circular detail / section views with curved Bezier leaders over `rect`.
pub(super) fn draw_detail_views(
    ui: &mut Ui,
    theme: &Theme,
    camera: &OrbitCamera,
    rect: Rect,
    detail_views: &mut [SectionDetailView],
    detail_textures: &HashMap<u64, TextureHandle>,
    dirty: &mut bool,
) -> DetailViewEvents {
    let mut ev = DetailViewEvents::default();
    if detail_views.is_empty() || rect.width() < 2.0 || rect.height() < 2.0 {
        return ev;
    }

    let aspect = rect.width() / rect.height();
    let vp = camera.view_proj_matrix(aspect);
    let painter = ui.painter_at(rect);

    for (idx, dv) in detail_views.iter_mut().enumerate() {
        let radius = (dv.radius_norm * rect.height()).clamp(44.0, 180.0);
        let center = pos2(
            rect.left() + dv.pos_norm[0].clamp(0.08, 0.92) * rect.width(),
            rect.top() + dv.pos_norm[1].clamp(0.10, 0.90) * rect.height(),
        );
        let hit_rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
        let resp = ui.interact(
            hit_rect,
            Id::new(("detail_view_circle", dv.id)),
            Sense::click_and_drag(),
        );
        if resp.dragged() {
            let d = resp.drag_delta();
            dv.pos_norm[0] = (dv.pos_norm[0] + d.x / rect.width()).clamp(0.08, 0.92);
            dv.pos_norm[1] = (dv.pos_norm[1] + d.y / rect.height()).clamp(0.10, 0.90);
            *dirty = true;
        }
        if resp.double_clicked() {
            ev.jump_to = Some(idx);
        }

        if let Some(anchor_pt) = project_point(vp, Vec3::from_array(dv.anchor), rect) {
            let anchor_rect = Rect::from_center_size(anchor_pt, vec2(20.0, 20.0));
            let anchor_resp = ui.interact(
                anchor_rect,
                Id::new(("detail_view_anchor", dv.id)),
                Sense::click_and_drag(),
            );
            if anchor_resp.hovered() || anchor_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if anchor_resp.dragged()
                && let Some(pos) = anchor_resp.interact_pointer_pos()
            {
                ev.drag_anchor = Some((
                    idx,
                    [pos.x, pos.y],
                    [rect.min.x, rect.min.y],
                    [rect.width(), rect.height()],
                ));
            }
            if anchor_resp.drag_stopped() {
                ev.invalidate_id = Some(dv.id);
            }
            draw_curved_leader(&painter, theme, anchor_pt, center, radius);
            let ring_col = if anchor_resp.hovered() || anchor_resp.dragged() {
                theme.colors.accent_warning
            } else {
                theme.colors.border_focus
            };
            painter.circle_filled(anchor_pt, 4.5, theme.colors.accent_primary);
            painter.circle_stroke(anchor_pt, 7.0, Stroke::new(1.75_f32, ring_col));
        }

        // Soft drop shadow
        painter.circle_filled(
            center + vec2(0.0, 3.0),
            radius + 2.0,
            Color32::from_black_alpha(64),
        );

        if let Some(tex) = detail_textures.get(&dv.id) {
            draw_textured_circle(&painter, center, radius, tex);
        } else {
            painter.circle_filled(center, radius, theme.colors.bg_panel);
        }

        let border_col = if resp.hovered() || resp.dragged() {
            theme.colors.accent_primary
        } else {
            theme.colors.border_focus
        };
        painter.circle_stroke(center, radius, Stroke::new(2.0_f32, border_col));

        // Modern title pill at bottom of circle
        let label_pos = pos2(center.x, center.y + radius + 4.0);
        let galley = painter.layout_no_wrap(
            dv.title.clone(),
            FontId::proportional(11.5),
            theme.colors.text_primary,
        );
        let pad = vec2(theme.spacing.sm, 2.5);
        let pill_rect = Rect::from_center_size(label_pos, galley.size() + pad * 2.0);
        painter.rect_filled(pill_rect, theme.rounding.lg, theme.colors.bg_panel);
        painter.rect_stroke(
            pill_rect,
            theme.rounding.lg,
            Stroke::new(1.0_f32, border_col),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            pill_rect.center() - galley.size() * 0.5,
            galley,
            theme.colors.text_primary,
        );
    }

    ev
}

fn draw_curved_leader(
    painter: &egui::Painter,
    theme: &Theme,
    anchor: Pos2,
    center: Pos2,
    radius: f32,
) {
    let dir = (anchor - center).normalized();
    let edge = center + dir * radius;
    let mid = anchor.lerp(edge, 0.5);
    let perp = vec2(-dir.y, dir.x);
    let dist = anchor.distance(edge);
    let bend = perp * (dist * 0.14).min(36.0);
    let c1 = anchor.lerp(mid, 0.5) + bend;
    let c2 = edge.lerp(mid, 0.5) + bend;

    let shadow = CubicBezierShape::from_points_stroke(
        [anchor, c1, c2, edge],
        false,
        Color32::TRANSPARENT,
        Stroke::new(3.5_f32, Color32::from_black_alpha(60)),
    );
    let curve = CubicBezierShape::from_points_stroke(
        [anchor, c1, c2, edge],
        false,
        Color32::TRANSPARENT,
        Stroke::new(1.75_f32, theme.colors.border_focus),
    );
    painter.add(Shape::CubicBezier(shadow));
    painter.add(Shape::CubicBezier(curve));
}

fn draw_textured_circle(painter: &egui::Painter, center: Pos2, radius: f32, tex: &TextureHandle) {
    const SEGMENTS: usize = 48;
    let mut mesh = Mesh::with_texture(tex.id());
    mesh.vertices.push(Vertex {
        pos: center,
        uv: pos2(0.5, 0.5),
        color: Color32::WHITE,
    });
    for i in 0..=SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * TAU;
        let (s, c) = a.sin_cos();
        mesh.vertices.push(Vertex {
            pos: pos2(center.x + c * radius, center.y + s * radius),
            uv: pos2(0.5 + 0.5 * c, 0.5 + 0.5 * s),
            color: Color32::WHITE,
        });
        if i > 0 {
            mesh.indices.push(0);
            mesh.indices.push(i as u32);
            mesh.indices.push((i + 1) as u32);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn project_point(view_proj: glam::Mat4, world: Vec3, rect: Rect) -> Option<Pos2> {
    let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < -1.0 || ndc.z > 1.0 {
        return None;
    }
    Some(pos2(
        rect.left() + (ndc.x * 0.5 + 0.5) * rect.width(),
        rect.top() + (0.5 - ndc.y * 0.5) * rect.height(),
    ))
}
