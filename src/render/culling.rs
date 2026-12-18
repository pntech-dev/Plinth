//! Camera view-frustum plane extraction and sphere culling for 5M+ polygon scenes.

use glam::{Mat4, Vec3, Vec4};

/// Six normalized view-frustum planes in world space (`[0, 1]` NDC depth).
#[derive(Debug, Clone, Copy)]
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    /// Extracts normalized frustum planes from a `projection * view` matrix.
    #[must_use]
    pub fn from_view_proj(view_proj: Mat4) -> Self {
        let m = view_proj.to_cols_array_2d();
        let row = |r: usize| Vec4::new(m[0][r], m[1][r], m[2][r], m[3][r]);
        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);

        let raw = [
            r3 + r0, // Left
            r3 - r0, // Right
            r3 + r1, // Bottom
            r3 - r1, // Top
            r2,      // Near (z >= 0)
            r3 - r2, // Far (z <= w)
        ];

        Self {
            planes: raw.map(normalize_plane),
        }
    }

    /// Returns `true` if a world-space sphere intersects or lies inside the frustum.
    #[must_use]
    pub fn contains_sphere(&self, center: Vec3, radius: f32) -> bool {
        self.planes
            .iter()
            .all(|p| p.truncate().dot(center) + p.w >= -radius)
    }
}

fn normalize_plane(p: Vec4) -> Vec4 {
    let len = p.truncate().length();
    if len > 1e-6 { p / len } else { p }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::camera::OrbitCamera;

    #[test]
    fn frustum_culls_offscreen_sphere_and_keeps_center() {
        let cam = OrbitCamera::default();
        let frustum = Frustum::from_view_proj(cam.view_proj_matrix(16.0 / 9.0));
        assert!(frustum.contains_sphere(cam.target, 10.0));
        assert!(!frustum.contains_sphere(Vec3::new(50_000.0, 0.0, 0.0), 5.0));
    }
}
