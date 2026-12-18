//! 3D translation gizmo projection, hit-testing, and axis-constrained drag math.

use glam::{Mat4, Vec2, Vec3, Vec4};

use super::camera::OrbitCamera;

/// Primary world-space translation axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    X = 0,
    Y = 1,
    Z = 2,
}

impl GizmoAxis {
    /// Unit direction vector in world space.
    #[must_use]
    pub const fn unit_vec(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }

    /// Short axis label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
        }
    }
}

/// Active 3D gizmo drag mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoDragMode {
    Axis(GizmoAxis),
    Free,
}

/// Screen-space projected gizmo origin and axis endpoints (in `egui` logical points).
#[derive(Debug, Clone, Copy)]
pub struct ProjectedGizmo {
    pub origin: [f32; 2],
    pub tips: [[f32; 2]; 3],
    pub world_axis_len: f32,
    pub origin_world: Vec3,
}

/// Projects the 3D gizmo into viewport logical coordinates with constant apparent size.
#[must_use]
pub fn project_gizmo(
    origin_world: Vec3,
    camera: &OrbitCamera,
    rect_min: [f32; 2],
    rect_size: [f32; 2],
) -> Option<ProjectedGizmo> {
    let aspect = (rect_size[0] / rect_size[1].max(1.0)).max(0.1);
    let view_proj = camera.view_proj_matrix(aspect);
    let dist = (camera.eye() - origin_world).length().max(1.0);
    let world_axis_len = dist * 0.16;

    let origin = project_point(origin_world, view_proj, rect_min, rect_size)?;
    let tip_x = project_point(
        origin_world + Vec3::X * world_axis_len,
        view_proj,
        rect_min,
        rect_size,
    )?;
    let tip_y = project_point(
        origin_world + Vec3::Y * world_axis_len,
        view_proj,
        rect_min,
        rect_size,
    )?;
    let tip_z = project_point(
        origin_world + Vec3::Z * world_axis_len,
        view_proj,
        rect_min,
        rect_size,
    )?;

    Some(ProjectedGizmo {
        origin,
        tips: [tip_x, tip_y, tip_z],
        world_axis_len,
        origin_world,
    })
}

/// Returns the hit gizmo center (`Free`) or closest axis within `threshold_pts`.
#[must_use]
pub fn hit_test_gizmo(
    cursor: [f32; 2],
    gizmo: &ProjectedGizmo,
    threshold_pts: f32,
) -> Option<GizmoDragMode> {
    let p = Vec2::from(cursor);
    let o = Vec2::from(gizmo.origin);
    if p.distance(o) <= threshold_pts + 2.0 {
        return Some(GizmoDragMode::Free);
    }
    hit_test_axis(cursor, gizmo, threshold_pts).map(GizmoDragMode::Axis)
}

/// Returns the closest gizmo axis within `threshold_pts` of the cursor, if any.
#[must_use]
pub fn hit_test_axis(
    cursor: [f32; 2],
    gizmo: &ProjectedGizmo,
    threshold_pts: f32,
) -> Option<GizmoAxis> {
    let p = Vec2::from(cursor);
    let o = Vec2::from(gizmo.origin);
    let axes = [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z];

    let mut best: Option<(GizmoAxis, f32)> = None;
    for (idx, axis) in axes.into_iter().enumerate() {
        let tip = Vec2::from(gizmo.tips[idx]);
        let d = point_segment_distance(p, o, tip);
        if d <= threshold_pts && best.is_none_or(|(_, best_d)| d < best_d) {
            best = Some((axis, d));
        }
    }
    best.map(|(axis, _)| axis)
}

/// Converts a 2D pointer drag delta into a world-space translation along `axis`.
#[must_use]
pub fn drag_delta_world(axis: GizmoAxis, drag_delta: [f32; 2], gizmo: &ProjectedGizmo) -> Vec3 {
    let o = Vec2::from(gizmo.origin);
    let tip = Vec2::from(gizmo.tips[axis as usize]);
    let screen_axis = tip - o;
    let screen_len_sq = screen_axis.length_squared();
    if screen_len_sq < 1e-4 {
        return Vec3::ZERO;
    }

    let delta = Vec2::from(drag_delta);
    let fraction = delta.dot(screen_axis) / screen_len_sq;
    axis.unit_vec() * (fraction * gizmo.world_axis_len)
}

/// Converts a 2D drag delta into free camera-plane or `Shift`-locked XZ-plane translation.
#[must_use]
pub fn drag_delta_free(
    drag_delta: [f32; 2],
    camera: &OrbitCamera,
    origin_world: Vec3,
    viewport_height: f32,
    constrain_xz: bool,
) -> Vec3 {
    let dist = (camera.eye() - origin_world).length().max(1.0);
    let half_fov = (camera.fov_deg * 0.5).to_radians();
    let world_per_px = (2.0 * dist * half_fov.tan()) / viewport_height.max(1.0);

    let forward = (camera.target - camera.eye()).normalize_or_zero();
    let right = forward.cross(Vec3::Y).normalize_or(Vec3::X);

    if constrain_xz {
        let flat_right = Vec3::new(right.x, 0.0, right.z).normalize_or(Vec3::X);
        let flat_fwd = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
        (flat_right * drag_delta[0] - flat_fwd * drag_delta[1]) * world_per_px
    } else {
        let up = right.cross(forward).normalize_or(Vec3::Y);
        (right * drag_delta[0] - up * drag_delta[1]) * world_per_px
    }
}

/// Projects a 3D world point into 2D logical/pixel coordinates within `rect`.
#[must_use]
pub fn project_point(
    world: Vec3,
    view_proj: Mat4,
    rect_min: [f32; 2],
    rect_size: [f32; 2],
) -> Option<[f32; 2]> {
    let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 1e-4 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    let x = rect_min[0] + (ndc.x * 0.5 + 0.5) * rect_size[0];
    let y = rect_min[1] + (0.5 - ndc.y * 0.5) * rect_size[1];
    Some([x, y])
}

fn point_segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq < 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_selects_closest_axis() {
        let gizmo = ProjectedGizmo {
            origin: [100.0, 100.0],
            tips: [[160.0, 100.0], [100.0, 40.0], [60.0, 130.0]],
            world_axis_len: 20.0,
            origin_world: Vec3::ZERO,
        };
        assert_eq!(
            hit_test_axis([135.0, 103.0], &gizmo, 8.0),
            Some(GizmoAxis::X)
        );
        assert_eq!(
            hit_test_axis([102.0, 65.0], &gizmo, 8.0),
            Some(GizmoAxis::Y)
        );
        assert_eq!(hit_test_axis([10.0, 10.0], &gizmo, 8.0), None);
    }

    #[test]
    fn drag_delta_projects_along_axis() {
        let gizmo = ProjectedGizmo {
            origin: [100.0, 100.0],
            tips: [[200.0, 100.0], [100.0, 0.0], [100.0, 100.0]],
            world_axis_len: 50.0,
            origin_world: Vec3::ZERO,
        };
        let d = drag_delta_world(GizmoAxis::X, [50.0, 20.0], &gizmo);
        assert!((d.x - 25.0).abs() < 1e-4);
        assert!(d.y.abs() < 1e-4);
        assert!(d.z.abs() < 1e-4);
    }
}
