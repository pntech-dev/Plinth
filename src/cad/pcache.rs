//! Binary `.pcache` geometry & assembly tree serialization (`bincode` + `lz4_flex`).

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::AssemblyNode;
use crate::render::mesh::{PartInfo, SceneMesh, Vertex, compute_bounds};

const PCACHE_MAGIC: [u8; 4] = *b"PLNT";
const PCACHE_VERSION: u32 = 1;

/// Serializable vertex stored inside `.pcache`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CachedVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub part_id: u32,
}

/// Serializable part metadata stored inside `.pcache`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedPartInfo {
    pub id: u32,
    pub name: String,
    pub center: [f32; 3],
}

/// Compressed binary geometry cache for instant reload bypassing OpenCascade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedScene {
    pub magic: [u8; 4],
    pub version: u32,
    pub source_sha256: String,
    pub root: AssemblyNode,
    pub vertices: Vec<CachedVertex>,
    pub indices: Vec<u32>,
    pub parts: Vec<CachedPartInfo>,
}

impl CachedScene {
    /// Builds a [`CachedScene`] from an existing [`SceneMesh`] and [`AssemblyNode`] tree.
    #[allow(dead_code)]
    #[must_use]
    pub fn from_scene(source_sha256: String, root: AssemblyNode, mesh: &SceneMesh) -> Self {
        Self {
            magic: PCACHE_MAGIC,
            version: PCACHE_VERSION,
            source_sha256,
            root,
            vertices: mesh
                .vertices
                .iter()
                .map(|v| CachedVertex {
                    position: v.position,
                    normal: v.normal,
                    part_id: v.part_id,
                })
                .collect(),
            indices: mesh.indices.clone(),
            parts: mesh
                .parts
                .iter()
                .map(|p| CachedPartInfo {
                    id: p.id,
                    name: p.name.clone(),
                    center: p.center.to_array(),
                })
                .collect(),
        }
    }

    /// Converts cached geometry into a GPU-ready [`SceneMesh`].
    #[must_use]
    pub fn to_scene_mesh(&self) -> SceneMesh {
        let vertices: Vec<Vertex> = self
            .vertices
            .iter()
            .map(|v| Vertex {
                position: v.position,
                normal: v.normal,
                part_id: v.part_id,
            })
            .collect();
        let bounds = compute_bounds(&vertices);
        let parts = self
            .parts
            .iter()
            .map(|p| PartInfo {
                id: p.id,
                name: p.name.clone(),
                center: Vec3::from(p.center),
            })
            .collect();
        SceneMesh {
            vertices,
            indices: self.indices.clone(),
            parts,
            bounds,
        }
    }
}

/// Serializes and compresses a [`CachedScene`] to a `.pcache` file.
#[allow(dead_code)]
pub fn save_pcache(path: &Path, scene: &CachedScene) -> Result<()> {
    let raw = bincode::serialize(scene).context("failed to serialize .pcache payload")?;
    let compressed = lz4_flex::compress_prepend_size(&raw);
    std::fs::write(path, compressed)
        .with_context(|| format!("failed to write .pcache file {}", path.display()))?;
    Ok(())
}

/// Reads, decompresses, and validates a `.pcache` file from disk.
pub fn load_pcache(path: &Path) -> Result<CachedScene> {
    let compressed = std::fs::read(path)
        .with_context(|| format!("failed to read .pcache file {}", path.display()))?;
    let raw = lz4_flex::decompress_size_prepended(&compressed)
        .with_context(|| format!("failed to decompress .pcache file {}", path.display()))?;
    let scene: CachedScene = bincode::deserialize(&raw)
        .with_context(|| format!("failed to deserialize .pcache file {}", path.display()))?;
    if scene.magic != PCACHE_MAGIC {
        bail!("invalid .pcache magic header in {}", path.display());
    }
    if scene.version != PCACHE_VERSION {
        bail!(
            "unsupported .pcache version {} in {}",
            scene.version,
            path.display()
        );
    }
    Ok(scene)
}

/// Computes lowercase hex SHA-256 of a file using streaming reads.
pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let file = File::open(path)
        .with_context(|| format!("failed to open {} for SHA-256", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];

    loop {
        let read = reader
            .read(&mut buf)
            .with_context(|| format!("failed to read {} for SHA-256", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok(hex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::build_test_tree;
    use crate::render::mesh::build_test_assembly;

    #[test]
    fn pcache_roundtrips_scene_and_mesh() -> Result<()> {
        let mesh = build_test_assembly();
        let tree = build_test_tree();
        let cached = CachedScene::from_scene(String::from("abc123"), tree.clone(), &mesh);

        let tmp_path = std::env::temp_dir().join("plinth_test_roundtrip.pcache");
        save_pcache(&tmp_path, &cached)?;
        let loaded = load_pcache(&tmp_path)?;
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(loaded.source_sha256, "abc123");
        assert_eq!(loaded.root, tree);
        assert_eq!(loaded.vertices.len(), mesh.vertices.len());
        assert_eq!(loaded.indices.len(), mesh.indices.len());
        let restored_mesh = loaded.to_scene_mesh();
        assert_eq!(restored_mesh.parts.len(), mesh.parts.len());
        Ok(())
    }
}
