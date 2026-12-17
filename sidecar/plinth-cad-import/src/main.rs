//! Isolated CAD import CLI sidecar (`plinth-cad-import.exe <input.step> <output.pcache>`).

use std::env;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const OCCT_RAW_MAGIC: &[u8; 8] = b"OCCTRAW1";
const PCACHE_MAGIC: [u8; 4] = *b"PLNT";
const PCACHE_VERSION: u32 = 1;
const OCCT_EXTRACT_EXE: &str = "occt-extract.exe";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AssemblyNode {
    id: u32,
    name: String,
    part_id: Option<u32>,
    children: Vec<AssemblyNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct CachedVertex {
    position: [f32; 3],
    normal: [f32; 3],
    part_id: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CachedPartInfo {
    id: u32,
    name: String,
    center: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CachedScene {
    magic: [u8; 4],
    version: u32,
    source_sha256: String,
    root: AssemblyNode,
    vertices: Vec<CachedVertex>,
    indices: Vec<u32>,
    parts: Vec<CachedPartInfo>,
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        bail!("Usage: plinth-cad-import.exe <input.step> <output.pcache>");
    }

    let input_step = PathBuf::from(&args[1]);
    let output_pcache = PathBuf::from(&args[2]);

    let source_sha256 = compute_file_sha256(&input_step)?;
    let raw_path = std::env::temp_dir().join(format!("plinth_occt_{}.raw", std::process::id()));

    run_occt_extractor(&input_step, &raw_path)?;
    let raw_bytes = std::fs::read(&raw_path)
        .with_context(|| format!("failed to read {}", raw_path.display()))?;
    let _ = std::fs::remove_file(&raw_path);

    let parsed = parse_occt_raw(&raw_bytes)?;
    let scene = CachedScene {
        magic: PCACHE_MAGIC,
        version: PCACHE_VERSION,
        source_sha256,
        root: parsed.root,
        vertices: parsed.vertices,
        indices: parsed.indices,
        parts: parsed.parts,
    };

    let serialized = bincode::serialize(&scene).context("failed to serialize .pcache")?;
    let compressed = lz4_flex::compress_prepend_size(&serialized);
    std::fs::write(&output_pcache, compressed)
        .with_context(|| format!("failed to write {}", output_pcache.display()))?;

    Ok(())
}

fn resolve_extractor_path() -> PathBuf {
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(OCCT_EXTRACT_EXE);
        if sibling.exists() {
            return sibling;
        }
    }
    PathBuf::from(OCCT_EXTRACT_EXE)
}

fn run_occt_extractor(step_path: &Path, raw_path: &Path) -> Result<()> {
    let extractor = resolve_extractor_path();
    let output = Command::new(&extractor)
        .arg(step_path)
        .arg(raw_path)
        .output()
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                anyhow::anyhow!(
                    "OpenCascade extractor '{}' not found. Build sidecar/occt-extract and place occt-extract.exe + OCCT DLLs next to plinth-cad-import.exe.",
                    extractor.display()
                )
            } else {
                anyhow::anyhow!("failed to launch {}: {err}", extractor.display())
            }
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "occt-extract failed (exit {:?}): {}",
            output.status.code(),
            stderr.trim()
        );
    }
    Ok(())
}

#[derive(Debug)]
struct ParsedOcctRaw {
    root: AssemblyNode,
    parts: Vec<CachedPartInfo>,
    vertices: Vec<CachedVertex>,
    indices: Vec<u32>,
}

fn parse_occt_raw(data: &[u8]) -> Result<ParsedOcctRaw> {
    let mut cur = RawCursor::new(data);
    let magic = cur.read_bytes(8)?;
    if magic != OCCT_RAW_MAGIC {
        bail!("invalid OCCTRAW1 magic header");
    }

    let root = read_node(&mut cur)?;

    let part_count = cur.read_u32()? as usize;
    let mut parts = Vec::with_capacity(part_count);
    for _ in 0..part_count {
        let id = cur.read_u32()?;
        let name = cur.read_string()?;
        let center = [cur.read_f32()?, cur.read_f32()?, cur.read_f32()?];
        parts.push(CachedPartInfo { id, name, center });
    }

    let vertex_count = cur.read_u32()? as usize;
    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        let position = [cur.read_f32()?, cur.read_f32()?, cur.read_f32()?];
        let normal = [cur.read_f32()?, cur.read_f32()?, cur.read_f32()?];
        let part_id = cur.read_u32()?;
        vertices.push(CachedVertex {
            position,
            normal,
            part_id,
        });
    }

    let index_count = cur.read_u32()? as usize;
    let mut indices = Vec::with_capacity(index_count);
    for _ in 0..index_count {
        indices.push(cur.read_u32()?);
    }

    Ok(ParsedOcctRaw {
        root,
        parts,
        vertices,
        indices,
    })
}

fn read_node(cur: &mut RawCursor<'_>) -> Result<AssemblyNode> {
    let id = cur.read_u32()?;
    let has_part = cur.read_u8()?;
    let raw_part_id = cur.read_u32()?;
    let part_id = if has_part != 0 {
        Some(raw_part_id)
    } else {
        None
    };
    let name = cur.read_string()?;
    let child_count = cur.read_u32()? as usize;
    let mut children = Vec::with_capacity(child_count);
    for _ in 0..child_count {
        children.push(read_node(cur)?);
    }
    Ok(AssemblyNode {
        id,
        name,
        part_id,
        children,
    })
}

struct RawCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> RawCursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(len).context("binary read overflow")?;
        if end > self.buf.len() {
            bail!("unexpected EOF in OCCTRAW1 stream");
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Result<f32> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_string(&mut self) -> Result<String> {
        let len = self.read_u32()? as usize;
        let bytes = self.read_bytes(len)?;
        String::from_utf8(bytes.to_vec()).context("invalid UTF-8 name in OCCTRAW1")
    }
}

fn compute_file_sha256(path: &Path) -> Result<String> {
    let file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buf)?;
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

    #[test]
    fn parses_valid_occtraw1_payload() -> Result<()> {
        let mut buf = Vec::new();
        buf.extend_from_slice(OCCT_RAW_MAGIC);
        // Root node: id=10, has_part=0, raw_part_id=0, name="Assy", child_count=1
        buf.extend_from_slice(&10_u32.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&0_u32.to_le_bytes());
        buf.extend_from_slice(&4_u32.to_le_bytes());
        buf.extend_from_slice(b"Assy");
        buf.extend_from_slice(&1_u32.to_le_bytes());
        // Child node: id=1, has_part=1, part_id=1, name="Box", child_count=0
        buf.extend_from_slice(&1_u32.to_le_bytes());
        buf.push(1);
        buf.extend_from_slice(&1_u32.to_le_bytes());
        buf.extend_from_slice(&3_u32.to_le_bytes());
        buf.extend_from_slice(b"Box");
        buf.extend_from_slice(&0_u32.to_le_bytes());
        // 1 part
        buf.extend_from_slice(&1_u32.to_le_bytes());
        buf.extend_from_slice(&1_u32.to_le_bytes());
        buf.extend_from_slice(&3_u32.to_le_bytes());
        buf.extend_from_slice(b"Box");
        for v in [0.0_f32, 0.0, 0.0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        // 3 vertices, 3 indices
        buf.extend_from_slice(&3_u32.to_le_bytes());
        for i in 0..3 {
            let p = [i as f32, 0.0, 0.0];
            let n = [0.0_f32, 1.0, 0.0];
            for v in p.into_iter().chain(n) {
                buf.extend_from_slice(&v.to_le_bytes());
            }
            buf.extend_from_slice(&1_u32.to_le_bytes());
        }
        buf.extend_from_slice(&3_u32.to_le_bytes());
        for idx in [0_u32, 1, 2] {
            buf.extend_from_slice(&idx.to_le_bytes());
        }

        let parsed = parse_occt_raw(&buf)?;
        assert_eq!(parsed.root.name, "Assy");
        assert_eq!(parsed.root.children.len(), 1);
        assert_eq!(parsed.parts.len(), 1);
        assert_eq!(parsed.vertices.len(), 3);
        assert_eq!(parsed.indices, vec![0, 1, 2]);
        Ok(())
    }
}
