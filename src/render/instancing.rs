//! Hardware instancing: prototype geometry deduplication and per-instance culling.

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::culling::Frustum;
use super::mesh::{PART_FLAG_HIDDEN, PART_FLAG_SELECTED, PartGpuData, SceneMesh, Vertex};

/// Per-instance GPU vertex attribute (`VertexStepMode::Instance`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct PartInstance {
    pub origin: [f32; 3],
    pub part_id: u32,
}

/// Returns the `wgpu` vertex buffer layout for [`PartInstance`] (slot 1).
#[must_use]
pub fn instance_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![3 => Float32x3, 4 => Uint32];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<PartInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &ATTRS,
    }
}

/// Single instance metadata for frustum and visibility culling.
#[derive(Debug, Clone, Copy)]
pub struct InstanceEntry {
    pub part_id: u32,
    pub origin: Vec3,
    pub center: Vec3,
    pub radius: f32,
}

/// Shared prototype index range and all instances using that geometry.
#[derive(Debug, Clone)]
pub struct PrototypeGroup {
    pub index_start: u32,
    pub index_end: u32,
    pub instances: Vec<InstanceEntry>,
}

/// Deduplicated GPU mesh data ready for instanced rendering.
#[derive(Debug)]
pub struct InstancedScene {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub groups: Vec<PrototypeGroup>,
}

/// Ready-to-draw instanced command `(index_range, instance_range)`.
#[derive(Debug, Clone)]
pub struct InstancedDrawCmd {
    pub index_range: Range<u32>,
    pub instance_range: Range<u32>,
}

/// Deduplicates identical part meshes into shared prototypes + [`InstanceEntry`] lists.
#[must_use]
pub fn build_instanced_scene(mesh: &SceneMesh) -> InstancedScene {
    let mut buckets: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let pid = mesh.vertices.get(tri[0] as usize).map_or(0, |v| v.part_id);
        buckets.entry(pid).or_default().extend_from_slice(tri);
    }

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut groups: Vec<PrototypeGroup> = Vec::new();
    let mut proto_map: HashMap<u64, Vec<usize>> = HashMap::new();

    for (part_id, tris) in buckets {
        let (local_verts, local_tris, origin, center, radius) =
            extract_normalized_part(&tris, &mesh.vertices);
        let sig = geometry_signature(&local_verts, &local_tris);

        let entry = InstanceEntry {
            part_id,
            origin,
            center,
            radius,
        };

        let matched = proto_map.get(&sig).and_then(|cands| {
            cands.iter().copied().find(|&gi| {
                let g = &groups[gi];
                let idx_len = (g.index_end - g.index_start) as usize;
                idx_len == local_tris.len() && proto_matches(&vertices, &indices, g, &local_verts)
            })
        });

        if let Some(gi) = matched {
            groups[gi].instances.push(entry);
        } else {
            let base_v = vertices.len() as u32;
            let index_start = indices.len() as u32;
            vertices.extend_from_slice(&local_verts);
            indices.extend(local_tris.iter().map(|&i| base_v + i));
            let index_end = indices.len() as u32;

            let gi = groups.len();
            groups.push(PrototypeGroup {
                index_start,
                index_end,
                instances: vec![entry],
            });
            proto_map.entry(sig).or_default().push(gi);
        }
    }

    InstancedScene {
        vertices,
        indices,
        groups,
    }
}

/// Builds visible solid + origin-ghost instance buffers and draw commands for a frame.
pub fn collect_instanced_draws(
    groups: &[PrototypeGroup],
    parts_data: &[PartGpuData],
    frustum: &Frustum,
) -> (
    Vec<PartInstance>,
    Vec<InstancedDrawCmd>,
    Vec<InstancedDrawCmd>,
) {
    let mut instances = Vec::new();
    let mut solid_cmds = Vec::new();
    let mut ghost_cmds = Vec::new();

    for group in groups {
        let start = instances.len() as u32;
        for inst in &group.instances {
            let gpu = parts_data
                .get(inst.part_id as usize)
                .copied()
                .unwrap_or_default();
            if (gpu.flags & PART_FLAG_HIDDEN) != 0 {
                continue;
            }
            let world_center = inst.center + Vec3::from(gpu.offset);
            if frustum.contains_sphere(world_center, inst.radius) {
                instances.push(PartInstance {
                    origin: inst.origin.to_array(),
                    part_id: inst.part_id,
                });
            }
        }
        let end = instances.len() as u32;
        if end > start {
            solid_cmds.push(InstancedDrawCmd {
                index_range: group.index_start..group.index_end,
                instance_range: start..end,
            });
        }
    }

    for group in groups {
        let start = instances.len() as u32;
        for inst in &group.instances {
            let gpu = parts_data
                .get(inst.part_id as usize)
                .copied()
                .unwrap_or_default();
            let is_hidden = (gpu.flags & PART_FLAG_HIDDEN) != 0;
            let is_selected = (gpu.flags & PART_FLAG_SELECTED) != 0;
            let has_offset = Vec3::from(gpu.offset).length() >= 0.5;
            if (is_hidden && !is_selected) || (!is_hidden && !has_offset) {
                continue;
            }
            let ghost_center = if is_hidden {
                inst.center + Vec3::from(gpu.offset)
            } else {
                inst.center
            };
            if frustum.contains_sphere(ghost_center, inst.radius) {
                instances.push(PartInstance {
                    origin: inst.origin.to_array(),
                    part_id: inst.part_id,
                });
            }
        }
        let end = instances.len() as u32;
        if end > start {
            ghost_cmds.push(InstancedDrawCmd {
                index_range: group.index_start..group.index_end,
                instance_range: start..end,
            });
        }
    }

    (instances, solid_cmds, ghost_cmds)
}

fn extract_normalized_part(
    tris: &[u32],
    all_verts: &[Vertex],
) -> (Vec<Vertex>, Vec<u32>, Vec3, Vec3, f32) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for &idx in tris {
        if let Some(v) = all_verts.get(idx as usize) {
            let p = Vec3::from(v.position);
            min = min.min(p);
            max = max.max(p);
        }
    }
    let origin = if min.x.is_finite() { min } else { Vec3::ZERO };
    let center = if min.x.is_finite() {
        (min + max) * 0.5
    } else {
        Vec3::ZERO
    };
    let radius = if min.x.is_finite() {
        (max - min).length() * 0.5
    } else {
        0.0
    };

    let mut remap: HashMap<u32, u32> = HashMap::new();
    let mut local_verts = Vec::new();
    let mut local_tris = Vec::with_capacity(tris.len());

    for &old_idx in tris {
        let new_idx = *remap.entry(old_idx).or_insert_with(|| {
            let v = all_verts[old_idx as usize];
            let id = local_verts.len() as u32;
            local_verts.push(Vertex {
                position: [
                    v.position[0] - origin.x,
                    v.position[1] - origin.y,
                    v.position[2] - origin.z,
                ],
                normal: v.normal,
                part_id: 0,
            });
            id
        });
        local_tris.push(new_idx);
    }

    (local_verts, local_tris, origin, center, radius)
}

fn geometry_signature(verts: &[Vertex], tris: &[u32]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    verts.len().hash(&mut hasher);
    tris.len().hash(&mut hasher);
    for v in verts {
        for c in v.position {
            (c * 100.0).round().to_bits().hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn proto_matches(
    all_verts: &[Vertex],
    all_indices: &[u32],
    group: &PrototypeGroup,
    local_verts: &[Vertex],
) -> bool {
    let first_v = all_indices[group.index_start as usize] as usize;
    if first_v + local_verts.len() > all_verts.len() {
        return false;
    }
    all_verts[first_v..first_v + local_verts.len()]
        .iter()
        .zip(local_verts)
        .all(|(a, b)| {
            (a.position[0] - b.position[0]).abs() < 1e-3
                && (a.position[1] - b.position[1]).abs() < 1e-3
                && (a.position[2] - b.position[2]).abs() < 1e-3
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::camera::OrbitCamera;
    use crate::render::mesh::build_test_assembly;

    #[test]
    fn test_assembly_deduplicates_four_standoffs_into_one_prototype() {
        let mesh = build_test_assembly();
        let instanced = build_instanced_scene(&mesh);
        assert_eq!(instanced.groups.len(), 3);
        let standoff_group = instanced
            .groups
            .iter()
            .find(|g| g.instances.len() == 4)
            .expect("four standoffs should share one prototype");
        assert_eq!(standoff_group.instances.len(), 4);
    }

    #[test]
    fn collect_draws_filters_hidden_and_emits_ghost_instances() {
        let mesh = build_test_assembly();
        let instanced = build_instanced_scene(&mesh);
        let cam = OrbitCamera::default();
        let frustum = Frustum::from_view_proj(cam.view_proj_matrix(16.0 / 9.0));
        let mut parts = vec![PartGpuData::default(); 7];
        parts[2].offset = [0.0, 20.0, 0.0];
        parts[3].flags = PART_FLAG_HIDDEN;

        let (buf, solid, ghost) = collect_instanced_draws(&instanced.groups, &parts, &frustum);
        assert_eq!(solid.len(), 3);
        assert_eq!(ghost.len(), 1);
        assert_eq!(buf.len(), 6);
    }
}
