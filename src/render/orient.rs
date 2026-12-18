//! Face-picking raycast and assembly orientation helpers (`Orient to Face`).

use std::collections::{HashMap, HashSet};

use glam::{Quat, Vec3, Vec4};

use super::camera::OrbitCamera;
use super::mesh::{SceneMesh, compute_bounds};
use crate::project::PartOffset;

/// Unprojects a viewport logical cursor position into a world-space `(origin, dir)` ray.
#[must_use]
pub fn screen_ray(
    cursor: [f32; 2],
    rect_min: [f32; 2],
    rect_size: [f32; 2],
    camera: &OrbitCamera,
) -> (Vec3, Vec3) {
    let w = rect_size[0].max(1.0);
    let h = rect_size[1].max(1.0);
    let ndc_x = ((cursor[0] - rect_min[0]) / w) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((cursor[1] - rect_min[1]) / h) * 2.0;

    let inv_vp = camera.view_proj_matrix((w / h).max(0.1)).inverse();
    let near_h = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let far_h = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);

    let near = near_h.truncate() / near_h.w.max(1e-6);
    let far = far_h.truncate() / far_h.w.max(1e-6);
    (near, (far - near).normalize_or_zero())
}

/// Raycasts against visible mesh triangles and returns `(part_id, hit_world_pos, face_normal)`.
#[must_use]
pub fn pick_face_hit(
    ray_origin: Vec3,
    ray_dir: Vec3,
    mesh: &SceneMesh,
    hidden_parts: &HashSet<u32>,
    part_offsets: &HashMap<u32, PartOffset>,
) -> Option<(u32, Vec3, Vec3)> {
    let mut best_t = f32::INFINITY;
    let mut best_hit = None;

    for tri in mesh.indices.as_chunks::<3>().0 {
        let v0_ref = mesh.vertices.get(tri[0] as usize)?;
        let v1_ref = mesh.vertices.get(tri[1] as usize)?;
        let v2_ref = mesh.vertices.get(tri[2] as usize)?;
        let pid = v0_ref.part_id;
        if hidden_parts.contains(&pid) {
            continue;
        }
        let off = part_offsets.get(&pid).copied().unwrap_or_default();
        let offset = Vec3::new(off.dx, off.dy, off.dz);

        let a = Vec3::from(v0_ref.position) + offset;
        let b = Vec3::from(v1_ref.position) + offset;
        let c = Vec3::from(v2_ref.position) + offset;

        if let Some(t) = ray_triangle(ray_origin, ray_dir, a, b, c)
            && t < best_t
        {
            let normal = (b - a).cross(c - a).normalize_or_zero();
            if normal.length_squared() > 0.5 {
                best_t = t;
                best_hit = Some((pid, ray_origin + ray_dir * t, normal));
            }
        }
    }

    best_hit
}

/// Raycasts against visible mesh triangles and returns the closest hit face's world normal.
#[must_use]
pub fn pick_face_normal(
    ray_origin: Vec3,
    ray_dir: Vec3,
    mesh: &SceneMesh,
    hidden_parts: &HashSet<u32>,
    part_offsets: &HashMap<u32, PartOffset>,
) -> Option<Vec3> {
    pick_face_hit(ray_origin, ray_dir, mesh, hidden_parts, part_offsets).map(|(_, _, n)| n)
}

/// Computes the shortest rotation aligning `face_normal` to `-Y` (down onto the ground plane).
#[must_use]
pub fn rotation_to_place_face_down(face_normal: Vec3) -> Quat {
    let n = face_normal.normalize_or_zero();
    if n.length_squared() < 0.5 {
        return Quat::IDENTITY;
    }
    if n.dot(Vec3::NEG_Y) < -0.9999 {
        Quat::from_rotation_x(std::f32::consts::PI)
    } else {
        Quat::from_rotation_arc(n, Vec3::NEG_Y)
    }
}

/// Rotates all mesh vertices, normals, part centers, and recomputes scene bounds.
pub fn rotate_scene_mesh(mesh: &mut SceneMesh, rot: Quat) {
    let rot = rot.normalize();
    for v in &mut mesh.vertices {
        v.position = (rot * Vec3::from(v.position)).to_array();
        v.normal = (rot * Vec3::from(v.normal)).normalize_or_zero().to_array();
    }
    for part in &mut mesh.parts {
        part.center = rot * part.center;
    }
    mesh.bounds = compute_bounds(&mesh.vertices);
}

fn ray_triangle(orig: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-6 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = orig - a;
    let u = s.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    (t > 1e-3).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::mesh::build_test_assembly;

    #[test]
    fn rotation_aligns_plus_z_face_to_minus_y() {
        let q = rotation_to_place_face_down(Vec3::Z);
        let aligned = q * Vec3::Z;
        assert!((aligned - Vec3::NEG_Y).length() < 1e-5);
    }

    #[test]
    fn raycast_hits_top_face_of_test_assembly() {
        let mesh = build_test_assembly();
        let orig = Vec3::new(0.0, 200.0, 0.0);
        let dir = Vec3::NEG_Y;
        let hit = pick_face_normal(orig, dir, &mesh, &HashSet::new(), &HashMap::new());
        assert_eq!(hit.map(|n| (n - Vec3::Y).length() < 1e-4), Some(true));
    }
}
