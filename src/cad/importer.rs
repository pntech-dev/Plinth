//! Background CAD importer: `.pcache` fast path and isolated OpenCascade CLI sidecar.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};

use super::AssemblyNode;
use super::pcache::{compute_file_sha256, load_pcache};
use crate::render::mesh::SceneMesh;

const SIDECAR_EXE: &str = "plinth-cad-import.exe";
/// Maximum total size of `.pcache` files in `AppData/Local/Plinth/cache` (2 GiB).
pub const MAX_CACHE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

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

/// Sequential stages of the CAD import pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImportStage {
    Hashing = 0,
    CheckingCache = 1,
    Tessellating = 2,
    LoadingCache = 3,
}

/// Structured progress payload emitted during background CAD import.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CadImportProgress {
    pub stage: ImportStage,
    pub fraction: f32,
}

/// Progress and completion messages sent from the CAD worker to the UI thread.
pub enum CadImportEvent {
    Progress(CadImportProgress),
    Finished(Box<Result<CadImportOutput>>),
}

/// Spawns a background thread to import a `.step`/`.stp` or `.pcache` file without blocking UI.
#[must_use]
pub fn spawn_import(source_path: PathBuf, ctx: egui::Context) -> Receiver<CadImportEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(CadImportEvent::Progress(CadImportProgress {
            stage: ImportStage::Hashing,
            fraction: 0.10,
        }));
        ctx.request_repaint();

        let result = import_blocking(&source_path, |progress| {
            let _ = tx.send(CadImportEvent::Progress(progress));
            ctx.request_repaint();
        });

        let _ = tx.send(CadImportEvent::Finished(Box::new(result)));
        ctx.request_repaint();
    });
    rx
}

/// Returns the application `.pcache` directory under `%LOCALAPPDATA%\Plinth\cache`.
#[must_use]
pub fn app_cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Plinth").join("cache")
}

/// Computes the `.pcache` path inside [`app_cache_dir`] for `step_path`.
#[allow(dead_code)]
#[must_use]
pub fn default_cache_path(step_path: &Path) -> PathBuf {
    let dir = app_cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let key = compute_file_sha256(step_path).unwrap_or_else(|_| {
        step_path.file_stem().map_or_else(
            || String::from("model"),
            |s| s.to_string_lossy().into_owned(),
        )
    });
    dir.join(format!("{key}.pcache"))
}

/// Evicts oldest `.pcache` files in `cache_dir` until total size is within `max_bytes`.
pub fn enforce_cache_limit(
    cache_dir: &Path,
    keep_path: Option<&Path>,
    max_bytes: u64,
) -> Result<()> {
    if !cache_dir.exists() {
        return Ok(());
    }

    let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total_bytes: u64 = 0;

    for entry in std::fs::read_dir(cache_dir)
        .with_context(|| format!("failed to read cache dir {}", cache_dir.display()))?
    {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("pcache") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let size = meta.len();
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        total_bytes = total_bytes.saturating_add(size);
        entries.push((path, size, mtime));
    }

    if total_bytes <= max_bytes {
        return Ok(());
    }

    entries.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, size, _) in entries {
        if total_bytes <= max_bytes {
            break;
        }
        if keep_path.is_some_and(|k| k == path) {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            total_bytes = total_bytes.saturating_sub(size);
        }
    }

    Ok(())
}

fn touch_cache_file(path: &Path) {
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Runs the `.pcache` lookup or OpenCascade CLI sidecar synchronously (called on worker thread).
pub fn import_blocking<F>(source_path: &Path, on_progress: F) -> Result<CadImportOutput>
where
    F: FnMut(CadImportProgress),
{
    import_blocking_in_dir(source_path, &app_cache_dir(), on_progress)
}

/// Runs `.pcache` lookup or OpenCascade CLI sidecar using an explicit `cache_dir`.
pub fn import_blocking_in_dir<F>(
    source_path: &Path,
    cache_dir: &Path,
    mut on_progress: F,
) -> Result<CadImportOutput>
where
    F: FnMut(CadImportProgress),
{
    let is_pcache = source_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pcache"));

    if is_pcache {
        on_progress(CadImportProgress {
            stage: ImportStage::LoadingCache,
            fraction: 0.75,
        });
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

    on_progress(CadImportProgress {
        stage: ImportStage::Hashing,
        fraction: 0.15,
    });
    let source_sha256 = compute_file_sha256(source_path)?;
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("failed to create cache dir {}", cache_dir.display()))?;
    let cache_path = cache_dir.join(format!("{source_sha256}.pcache"));

    on_progress(CadImportProgress {
        stage: ImportStage::CheckingCache,
        fraction: 0.35,
    });
    if cache_path.exists()
        && let Ok(cached) = load_pcache(&cache_path)
        && cached.source_sha256 == source_sha256
    {
        on_progress(CadImportProgress {
            stage: ImportStage::LoadingCache,
            fraction: 0.85,
        });
        touch_cache_file(&cache_path);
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

    on_progress(CadImportProgress {
        stage: ImportStage::Tessellating,
        fraction: 0.55,
    });
    run_occt_sidecar(source_path, &cache_path)?;

    on_progress(CadImportProgress {
        stage: ImportStage::LoadingCache,
        fraction: 0.90,
    });
    let cached = load_pcache(&cache_path)?;
    let _ = enforce_cache_limit(cache_dir, Some(&cache_path), MAX_CACHE_BYTES);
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

    #[test]
    fn enforce_cache_limit_evicts_oldest_entries_keeping_newest() -> Result<()> {
        let dir = std::env::temp_dir().join("plinth_cache_evict_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;

        let old_p = dir.join("old.pcache");
        let mid_p = dir.join("mid.pcache");
        let new_p = dir.join("new.pcache");

        std::fs::write(&old_p, vec![1_u8; 60])?;
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&mid_p, vec![2_u8; 60])?;
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&new_p, vec![3_u8; 60])?;

        enforce_cache_limit(&dir, Some(&new_p), 120)?;

        assert!(!old_p.exists());
        assert!(mid_p.exists());
        assert!(new_p.exists());

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
