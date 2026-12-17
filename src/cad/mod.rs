//! CAD import and geometry caching subsystem (isolated OCCT CLI sidecar + `.pcache`).

use std::path::PathBuf;

/// Metadata for an imported CAD assembly node.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssemblyNode {
    pub id: u32,
    pub name: String,
    pub children: Vec<AssemblyNode>,
}

/// Request sent to the background CAD import worker.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct CadImportRequest {
    pub step_path: PathBuf,
    pub cache_path: PathBuf,
}
