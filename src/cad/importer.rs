//! Background CAD importer: `.pcache` fast path and isolated OpenCascade CLI sidecar.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

use anyhow::{Result, bail};

use super::AssemblyNode;
use super::pcache::{compute_file_sha256, load_pcache};
use crate::render::mesh::SceneMesh;

const SIDECAR_EXE: &str = "plinth-cad-import.exe";

/// Successful CAD import payload returned from the background worker.
#[allow(dead_code)]
#[derive(Debug)]
pub struct CadImportOutput {
    pub source_path: PathBuf,
    pub source_sha256: String,
    pub cache_path: PathBuf,
    pub root: AssemblyNode,
    pub mesh: SceneMesh,
    pub loaded_from_cache: bool,
}

/// Progress and completion messages sent from the CAD worker to the UI thread.
pub enum CadImportEvent {
    Status(String),
    Finished(Box<Result<CadImportOutput>>),
}

/// Spawns a background thread to import a `.step`/`.stp` or `.pcache` file without blocking UI.
#[must_use]
pub fn spawn_import(source_path: PathBuf, ctx: egui::Context) -> Receiver<CadImportEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(CadImportEvent::Status(String::from("Hashing CAD file...")));
        ctx.request_repaint();

        let result = import_blocking(&source_path, |msg| {
            let _ = tx.send(CadImportEvent::Status(msg));
            ctx.request_repaint();
        });

        let _ = tx.send(CadImportEvent::Finished(Box::new(result)));
        ctx.request_repaint();
    });
    rx
}

/// Computes the `.pcache` path alongside a source `.step` file.
#[must_use]
pub fn default_cache_path(step_path: &Path) -> PathBuf {
    step_path.with_extension("pcache")
}

/// Runs the `.pcache` lookup or OpenCascade CLI sidecar synchronously (called on worker thread).
pub fn import_blocking<F>(source_path: &Path, mut on_status: F) -> Result<CadImportOutput>
where
    F: FnMut(String),
{
    let is_pcache = source_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pcache"));

    if is_pcache {
        on_status(String::from("Loading .pcache..."));
        let cached = load_pcache(source_path)?;
        let mesh = cached.to_scene_mesh();
        return Ok(CadImportOutput {
            source_path: source_path.to_path_buf(),
            source_sha256: cached.source_sha256.clone(),
            cache_path: source_path.to_path_buf(),
            root: cached.root,
            mesh,
            loaded_from_cache: true,
        });
    }

    let source_sha256 = compute_file_sha256(source_path)?;
    let cache_path = default_cache_path(source_path);

    if cache_path.exists()
        && let Ok(cached) = load_pcache(&cache_path)
        && cached.source_sha256 == source_sha256
    {
        on_status(String::from("Loaded from .pcache"));
        let mesh = cached.to_scene_mesh();
        return Ok(CadImportOutput {
            source_path: source_path.to_path_buf(),
            source_sha256,
            cache_path,
            root: cached.root,
            mesh,
            loaded_from_cache: true,
        });
    }

    on_status(String::from("Tessellating STEP via OCCT sidecar..."));
    run_occt_sidecar(source_path, &cache_path)?;

    on_status(String::from("Loading generated .pcache..."));
    let cached = load_pcache(&cache_path)?;
    let mesh = cached.to_scene_mesh();
    Ok(CadImportOutput {
        source_path: source_path.to_path_buf(),
        source_sha256,
        cache_path,
        root: cached.root,
        mesh,
        loaded_from_cache: false,
    })
}

fn resolve_sidecar_path() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe()
        && let Some(dir) = exe_path.parent()
    {
        let sibling = dir.join(SIDECAR_EXE);
        if sibling.exists() {
            return sibling;
        }
    }
    PathBuf::from(SIDECAR_EXE)
}

fn run_occt_sidecar(step_path: &Path, cache_path: &Path) -> Result<()> {
    let sidecar = resolve_sidecar_path();
    let output = Command::new(&sidecar)
        .arg(step_path)
        .arg(cache_path)
        .output()
        .map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                anyhow::anyhow!(
                    "OpenCascade sidecar '{}' not found. Place it next to plinth.exe or open a .pcache file.",
                    sidecar.display()
                )
            } else {
                anyhow::anyhow!("failed to launch {}: {err}", sidecar.display())
            }
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "CAD sidecar failed (exit {:?}): {}",
            output.status.code(),
            stderr.trim()
        );
    }

    if !cache_path.exists() {
        bail!(
            "CAD sidecar exited cleanly but did not produce {}",
            cache_path.display()
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cad::build_test_tree;
    use crate::cad::pcache::{CachedScene, save_pcache};
    use crate::render::mesh::build_test_assembly;

    #[test]
    fn import_blocking_loads_pcache_directly() -> Result<()> {
        let mesh = build_test_assembly();
        let tree = build_test_tree();
        let cached = CachedScene::from_scene(String::from("hash123"), tree.clone(), &mesh);

        let tmp_path = std::env::temp_dir().join("plinth_importer_test.pcache");
        save_pcache(&tmp_path, &cached)?;

        let out = import_blocking(&tmp_path, |_| {})?;
        let _ = std::fs::remove_file(&tmp_path);

        assert!(out.loaded_from_cache);
        assert_eq!(out.source_sha256, "hash123");
        assert_eq!(out.root, tree);
        assert_eq!(out.mesh.parts.len(), mesh.parts.len());
        Ok(())
    }
}
