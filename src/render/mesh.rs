//! Vertex layout, part metadata, bounding boxes, and procedural test assembly geometry.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// GPU vertex format shared across technical illustration and picking passes.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub part_id: u32,
}

/// Per-part GPU transform and visibility/selection flags.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct PartGpuData {
    pub offset: [f32; 3],
    pub flags: u32,
}

/// Bitflag: part is selected/active in the current step.
pub const PART_FLAG_SELECTED: u32 = 1 << 0;
/// Bitflag: part is currently hovered by the pointer.
pub const PART_FLAG_HOVERED: u32 = 1 << 1;
/// Bitflag: part is hidden.
pub const PART_FLAG_HIDDEN: u32 = 1 << 2;

/// Metadata for a single CAD part in the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct PartInfo {
    pub id: u32,
    pub name: String,
    pub center: Vec3,
}

/// Axis-aligned bounding box in world-space millimeters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub min: Vec3,
    pub max: Vec3,
}

impl BoundingBox {
    /// Computes the center point of the bounding box.
    #[must_use]
    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Computes the diagonal half-length of the bounding box.
    #[must_use]
    pub fn radius(self) -> f32 {
        (self.max - self.min).length() * 0.5
    }
}

/// CPU-side indexed mesh ready for static GPU buffer upload.
#[derive(Debug, Clone)]
pub struct SceneMesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub parts: Vec<PartInfo>,
    pub bounds: BoundingBox,
}

/// Generates a multi-part procedural test assembly for Stage 1–3 verification.
#[must_use]
pub fn build_test_assembly() -> SceneMesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut parts = Vec::new();

    // Part 1: Base plate (160 x 14 x 110 mm)
    let base_center = Vec3::new(0.0, 7.0, 0.0);
    push_box(
        &mut vertices,
        &mut indices,
        base_center,
        Vec3::new(160.0, 14.0, 110.0),
        1,
    );
    parts.push(PartInfo {
        id: 1,
        name: String::from("Base_Plate"),
        center: base_center,
    });

    // Part 2: Upper stepped cover (110 x 12 x 76 mm + raised center boss)
    push_box(
        &mut vertices,
        &mut indices,
        Vec3::new(0.0, 44.0, 0.0),
        Vec3::new(110.0, 12.0, 76.0),
        2,
    );
    push_box(
        &mut vertices,
        &mut indices,
        Vec3::new(0.0, 56.0, 0.0),
        Vec3::new(56.0, 12.0, 42.0),
        2,
    );
    parts.push(PartInfo {
        id: 2,
        name: String::from("Top_Cover_Stepped"),
        center: Vec3::new(0.0, 48.0, 0.0),
    });

    // Parts 3..=6: Four corner standoffs
    let corners = [
        (-62.0_f32, -38.0_f32, 3_u32, "Standoff_FL"),
        (62.0_f32, -38.0_f32, 4_u32, "Standoff_FR"),
        (-62.0_f32, 38.0_f32, 5_u32, "Standoff_RL"),
        (62.0_f32, 38.0_f32, 6_u32, "Standoff_RR"),
    ];
    for (x, z, part_id, name) in corners {
        push_cylinder_oct(
            &mut vertices,
            &mut indices,
            Vec3::new(x, 14.0, z),
            7.0,
            24.0,
            part_id,
        );
        parts.push(PartInfo {
            id: part_id,
            name: String::from(name),
            center: Vec3::new(x, 26.0, z),
        });
    }

    let bounds = compute_bounds(&vertices);
    SceneMesh {
        vertices,
        indices,
        parts,
        bounds,
    }
}

#[must_use]
pub fn compute_bounds(vertices: &[Vertex]) -> BoundingBox {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for v in vertices {
        let p = Vec3::from(v.position);
        min = min.min(p);
        max = max.max(p);
    }
    if vertices.is_empty() {
        BoundingBox {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
        }
    } else {
        BoundingBox { min, max }
    }
}

fn push_box(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    size: Vec3,
    part_id: u32,
) {
    let h = size * 0.5;
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [1.0, 0.0, 0.0],
            [
                [h.x, -h.y, h.z],
                [h.x, -h.y, -h.z],
                [h.x, h.y, -h.z],
                [h.x, h.y, h.z],
            ],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-h.x, -h.y, -h.z],
                [-h.x, -h.y, h.z],
                [-h.x, h.y, h.z],
                [-h.x, h.y, -h.z],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [
                [-h.x, h.y, h.z],
                [h.x, h.y, h.z],
                [h.x, h.y, -h.z],
                [-h.x, h.y, -h.z],
            ],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-h.x, -h.y, -h.z],
                [h.x, -h.y, -h.z],
                [h.x, -h.y, h.z],
                [-h.x, -h.y, h.z],
            ],
        ),
        (
            [0.0, 0.0, 1.0],
            [
                [-h.x, -h.y, h.z],
                [h.x, -h.y, h.z],
                [h.x, h.y, h.z],
                [-h.x, h.y, h.z],
            ],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [h.x, -h.y, -h.z],
                [-h.x, -h.y, -h.z],
                [-h.x, h.y, -h.z],
                [h.x, h.y, -h.z],
            ],
        ),
    ];

    for (normal, corners) in faces {
        let base = vertices.len() as u32;
        for c in corners {
            vertices.push(Vertex {
                position: [center.x + c[0], center.y + c[1], center.z + c[2]],
                normal,
                part_id,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn push_cylinder_oct(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    base_center: Vec3,
    radius: f32,
    height: f32,
    part_id: u32,
) {
    const SIDES: usize = 8;
    let y0 = base_center.y;
    let y1 = base_center.y + height;

    for i in 0..SIDES {
        let a0 = (i as f32) * std::f32::consts::TAU / (SIDES as f32);
        let a1 = ((i + 1) as f32) * std::f32::consts::TAU / (SIDES as f32);
        let mid = (a0 + a1) * 0.5;
        let side_n = [mid.cos(), 0.0, mid.sin()];

        let p0 = [
            base_center.x + radius * a0.cos(),
            y0,
            base_center.z + radius * a0.sin(),
        ];
        let p1 = [
            base_center.x + radius * a1.cos(),
            y0,
            base_center.z + radius * a1.sin(),
        ];
        let p2 = [p1[0], y1, p1[2]];
        let p3 = [p0[0], y1, p0[2]];

        let base = vertices.len() as u32;
        for pos in [p0, p1, p2, p3] {
            vertices.push(Vertex {
                position: pos,
                normal: side_n,
                part_id,
            });
        }
        // Wind side quads counter-clockwise (outward normals) for Back-face culling.
        indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }

    for (y, ny, flip) in [(y1, 1.0_f32, false), (y0, -1.0_f32, true)] {
        let center_idx = vertices.len() as u32;
        vertices.push(Vertex {
            position: [base_center.x, y, base_center.z],
            normal: [0.0, ny, 0.0],
            part_id,
        });
        for i in 0..SIDES {
            let a = (i as f32) * std::f32::consts::TAU / (SIDES as f32);
            vertices.push(Vertex {
                position: [
                    base_center.x + radius * a.cos(),
                    y,
                    base_center.z + radius * a.sin(),
                ],
                normal: [0.0, ny, 0.0],
                part_id,
            });
        }
        for i in 0..SIDES {
            let i0 = center_idx + 1 + (i as u32);
            let i1 = center_idx + 1 + (((i + 1) % SIDES) as u32);
            if flip {
                indices.extend_from_slice(&[center_idx, i0, i1]);
            } else {
                indices.extend_from_slice(&[center_idx, i1, i0]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assembly_has_valid_bounds_indices_and_parts() {
        let mesh = build_test_assembly();
        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.indices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        assert_eq!(mesh.parts.len(), 6);
        assert!(mesh.bounds.max.x > mesh.bounds.min.x);
    }
}
