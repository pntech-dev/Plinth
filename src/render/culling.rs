//! Per-part index batching and camera frustum culling for 5M+ polygon assemblies.

use std::collections::BTreeMap;
use std::ops::Range;

use glam::{Mat4, Vec3, Vec4};

use super::mesh::{PART_FLAG_HIDDEN, PartGpuData, SceneMesh};

/// Contiguous index buffer slice and bounding sphere for a single CAD part.
#[derive(Debug, Clone, Copy)]
pub struct PartDrawBatch {
    pub part_id: u32,
    pub index_start: u32,
    pub index_end: u32,
    pub center: Vec3,
    pub radius: f32,
}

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

/// Groups triangle indices by `part_id` into contiguous [`PartDrawBatch`]es.
#[must_use]
pub fn build_part_batches(mesh: &SceneMesh) -> (Vec<u32>, Vec<PartDrawBatch>) {
    let mut buckets: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for tri in mesh.indices.chunks_exact(3) {
        let pid = mesh.vertices.get(tri[0] as usize).map_or(0, |v| v.part_id);
        buckets.entry(pid).or_default().extend_from_slice(tri);
    }

    let mut sorted_indices = Vec::with_capacity(mesh.indices.len());
    let mut batches = Vec::with_capacity(buckets.len());

    for (part_id, tris) in buckets {
        let index_start = sorted_indices.len() as u32;
        let (center, radius) = compute_batch_sphere(&tris, &mesh.vertices);
        sorted_indices.extend_from_slice(&tris);
        let index_end = sorted_indices.len() as u32;

        batches.push(PartDrawBatch {
            part_id,
            index_start,
            index_end,
            center,
            radius,
        });
    }

    (sorted_indices, batches)
}

fn compute_batch_sphere(indices: &[u32], vertices: &[super::mesh::Vertex]) -> (Vec3, f32) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for &idx in indices {
        if let Some(v) = vertices.get(idx as usize) {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
        }
    }
    if !min.x.is_finite() {
        return (Vec3::ZERO, 0.0);
    }
    let center = (min + max) * 0.5;
    let radius = (max - min).length() * 0.5;
    (center, radius)
}

/// Filters `batches` by visibility flags and `frustum`, merging adjacent index ranges.
#[must_use]
pub fn collect_visible_ranges(
    batches: &[PartDrawBatch],
    parts_data: &[PartGpuData],
    frustum: &Frustum,
) -> Vec<Range<u32>> {
    let mut ranges: Vec<Range<u32>> = Vec::with_capacity(batches.len());

    for batch in batches {
        let gpu = parts_data
            .get(batch.part_id as usize)
            .copied()
            .unwrap_or_default();
        if (gpu.flags & PART_FLAG_HIDDEN) != 0 {
            continue;
        }
        let world_center = batch.center + Vec3::from(gpu.offset);
        if !frustum.contains_sphere(world_center, batch.radius) {
            continue;
        }

        if let Some(last) = ranges.last_mut()
            && last.end == batch.index_start
        {
            last.end = batch.index_end;
        } else {
            ranges.push(batch.index_start..batch.index_end);
        }
    }

    ranges
}

/// Collects index ranges for visible parts with non-zero offsets to draw as origin ghosts.
#[must_use]
pub fn collect_offset_ghost_ranges(
    batches: &[PartDrawBatch],
    parts_data: &[PartGpuData],
    frustum: &Frustum,
) -> Vec<Range<u32>> {
    let mut ranges: Vec<Range<u32>> = Vec::new();

    for batch in batches {
        let gpu = parts_data
            .get(batch.part_id as usize)
            .copied()
            .unwrap_or_default();
        if (gpu.flags & PART_FLAG_HIDDEN) != 0 || Vec3::from(gpu.offset).length() < 0.5 {
            continue;
        }
        if !frustum.contains_sphere(batch.center, batch.radius) {
            continue;
        }

        if let Some(last) = ranges.last_mut()
            && last.end == batch.index_start
        {
            last.end = batch.index_end;
        } else {
            ranges.push(batch.index_start..batch.index_end);
        }
    }

    ranges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::camera::OrbitCamera;
    use crate::render::mesh::build_test_assembly;

    #[test]
    fn frustum_culls_offscreen_sphere_and_keeps_center() {
        let cam = OrbitCamera::default();
        let frustum = Frustum::from_view_proj(cam.view_proj_matrix(16.0 / 9.0));
        assert!(frustum.contains_sphere(cam.target, 10.0));
        assert!(!frustum.contains_sphere(Vec3::new(50_000.0, 0.0, 0.0), 5.0));
    }

    #[test]
    fn visible_ranges_skip_hidden_parts_and_merge_contiguous() {
        let mesh = build_test_assembly();
        let (sorted, batches) = build_part_batches(&mesh);
        assert_eq!(sorted.len(), mesh.indices.len());
        assert_eq!(batches.len(), 6);

        let cam = OrbitCamera::default();
        let frustum = Frustum::from_view_proj(cam.view_proj_matrix(16.0 / 9.0));
        let mut parts_data = vec![PartGpuData::default(); 7];

        let all = collect_visible_ranges(&batches, &parts_data, &frustum);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0], 0..(sorted.len() as u32));

        parts_data[3].flags = PART_FLAG_HIDDEN;
        let partial = collect_visible_ranges(&batches, &parts_data, &frustum);
        assert_eq!(partial.len(), 2);
    }
}
