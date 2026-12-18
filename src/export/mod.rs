//! Offscreen batch rendering and Typst A4 PDF manual compilation.

pub mod typst_template;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use anyhow::{Context, Result};
use typst_as_lib::TypstEngine;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;

use crate::project::{CameraAspect, Project};
use crate::render::ViewportPalette;
use crate::render::mesh::{PartInfo, SceneMesh};
use crate::render::offscreen::OffscreenStepRenderer;

/// Progress and completion events from the background PDF export worker.
pub enum ExportEvent {
    Status(String),
    Finished(Result<PathBuf>),
}

/// Spawns a background thread to render all steps offscreen and compile an A4 PDF via `typst`.
#[must_use]
pub fn spawn_pdf_export(
    device: wgpu::Device,
    queue: wgpu::Queue,
    project: Project,
    mesh: SceneMesh,
    palette: ViewportPalette,
    output_pdf: PathBuf,
    ctx: egui::Context,
) -> Receiver<ExportEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = run_pdf_export(
            device,
            queue,
            &project,
            &mesh,
            &mesh.parts,
            palette,
            &output_pdf,
            |msg| {
                let _ = tx.send(ExportEvent::Status(msg));
                ctx.request_repaint();
            },
        );
        let _ = tx.send(ExportEvent::Finished(res));
        ctx.request_repaint();
    });
    rx
}

#[allow(clippy::too_many_arguments)]
fn run_pdf_export<F>(
    device: wgpu::Device,
    queue: wgpu::Queue,
    project: &Project,
    mesh: &SceneMesh,
    parts: &[PartInfo],
    palette: ViewportPalette,
    output_pdf: &Path,
    mut on_status: F,
) -> Result<PathBuf>
where
    F: FnMut(String),
{
    let work_dir = std::env::temp_dir().join("plinth_pdf_export");
    std::fs::create_dir_all(&work_dir)
        .with_context(|| format!("failed to create export dir {}", work_dir.display()))?;

    let mut renderer_16x9: Option<OffscreenStepRenderer> = None;
    let mut renderer_4x3: Option<OffscreenStepRenderer> = None;
    let mut detail_renderer: Option<OffscreenStepRenderer> = None;
    let total = project.steps.len();
    for (idx, step) in project.steps.iter().enumerate() {
        on_status(format!("Rendering step {}/{total}...", idx + 1));
        let png_path = work_dir.join(format!("step_{:02}.png", idx + 1));
        let slot = match step.camera_aspect {
            CameraAspect::Ratio16x9 => &mut renderer_16x9,
            CameraAspect::Ratio4x3 => &mut renderer_4x3,
        };
        let renderer = slot.get_or_insert_with(|| {
            let (w, h) = step.camera_aspect.export_dimensions();
            OffscreenStepRenderer::new_supersampled(
                device.clone(),
                queue.clone(),
                mesh,
                palette,
                w,
                h,
                2,
            )
        });
        renderer.render_step_to_png(step, parts, &png_path)?;

        if !step.detail_views.is_empty() && detail_renderer.is_none() {
            detail_renderer = Some(OffscreenStepRenderer::new_supersampled(
                device.clone(),
                queue.clone(),
                mesh,
                palette,
                800,
                800,
                2,
            ));
        }
        if let Some(dv_ren) = &detail_renderer {
            for (dv_idx, dv) in step.detail_views.iter().enumerate() {
                let dv_step = dv.to_render_step(step);
                let dv_path =
                    work_dir.join(format!("step_{:02}_detail_{:02}.png", idx + 1, dv_idx + 1));
                dv_ren.render_step_to_png(&dv_step, parts, &dv_path)?;
            }
        }
    }

    on_status(String::from("Compiling A4 PDF..."));
    let typ_src = typst_template::generate_typst_document(project, parts, "2026-12-17");
    compile_typst_embedded(&work_dir, typ_src, output_pdf)?;
    Ok(output_pdf.to_path_buf())
}

fn compile_typst_embedded(work_dir: &Path, typ_src: String, output_pdf: &Path) -> Result<()> {
    let engine = TypstEngine::builder()
        .main_file(typ_src)
        .with_file_system_resolver(work_dir)
        .search_fonts_with(TypstKitFontOptions::default())
        .build();

    let doc = engine
        .compile()
        .output
        .map_err(|err| anyhow::anyhow!("typst compile error: {err}"))?;

    let pdf_bytes = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default())
        .map_err(|err| anyhow::anyhow!("typst pdf export error: {err:?}"))?;

    std::fs::write(output_pdf, pdf_bytes)
        .with_context(|| format!("failed to write PDF {}", output_pdf.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_typst_generates_pdf_bytes() -> Result<()> {
        let tmp_dir = std::env::temp_dir().join("plinth_pdf_unit_test");
        std::fs::create_dir_all(&tmp_dir)?;
        let out_pdf = tmp_dir.join("test.pdf");
        compile_typst_embedded(
            &tmp_dir,
            String::from("= Plinth Test\nHello PDF."),
            &out_pdf,
        )?;
        let bytes = std::fs::read(&out_pdf)?;
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert!(bytes.starts_with(b"%PDF-"));
        Ok(())
    }

    #[test]
    fn e2e_step_cache_steps_to_pdf_pipeline() -> Result<()> {
        use std::fs::File;
        use std::io::BufWriter;

        use crate::cad::build_test_tree;
        use crate::cad::importer::import_blocking_in_dir;
        use crate::cad::pcache::{CachedScene, compute_file_sha256, save_pcache};
        use crate::project::{AssemblyStep, PartOffset};
        use crate::render::camera::OrbitCamera;
        use crate::render::culling::Frustum;
        use crate::render::instancing::{build_instanced_scene, collect_instanced_draws};
        use crate::render::mesh::{PartGpuData, build_test_assembly};

        let tmp_dir = std::env::temp_dir().join("plinth_e2e_pipeline_test");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir)?;

        // 1. Mock STEP file -> .pcache -> CAD importer fast path
        let step_path = tmp_dir.join("assembly.step");
        std::fs::write(
            &step_path,
            b"ISO-10303-21;HEADER;ENDSEC;DATA;ENDSEC;END-ISO-10303-21;",
        )?;
        let sha256 = compute_file_sha256(&step_path)?;
        let mesh = build_test_assembly();
        let tree = build_test_tree();
        let cached = CachedScene::from_scene(sha256.clone(), tree, &mesh);
        let cache_dir = tmp_dir.join("cache");
        std::fs::create_dir_all(&cache_dir)?;
        let cache_path = cache_dir.join(format!("{sha256}.pcache"));
        save_pcache(&cache_path, &cached)?;

        let imported = import_blocking_in_dir(&step_path, &cache_dir, |_| {})?;
        assert!(imported.loaded_from_cache);
        assert_eq!(imported.source_sha256, sha256);
        assert_eq!(imported.mesh.parts.len(), 6);

        // 2. Hardware instancing + frustum culling
        let instanced = build_instanced_scene(&imported.mesh);
        assert_eq!(instanced.groups.len(), 3);
        let cam = OrbitCamera::default();
        let frustum = Frustum::from_view_proj(cam.view_proj_matrix(16.0 / 9.0));
        let mut gpu_parts = vec![PartGpuData::default(); 7];
        gpu_parts[3].offset = [0.0, 25.0, 0.0];
        let (_buf, solid, ghost) = collect_instanced_draws(&instanced.groups, &gpu_parts, &frustum);
        assert!(!solid.is_empty());
        assert_eq!(ghost.len(), 1);

        // 3. Assembly steps + .plinth project roundtrip
        let mut project = Project::default();
        project.metadata.title = String::from("E2E Test Assembly");
        let mut step2 = AssemblyStep::new(2, "Step 02: Install Standoffs");
        step2.highlighted_part_ids = vec![3, 4];
        step2.part_offsets.insert(
            3,
            PartOffset {
                dx: 0.0,
                dy: 25.0,
                dz: 0.0,
            },
        );
        project.steps.push(step2);

        let plinth_path = tmp_dir.join("test.plinth");
        project.save_to_path(&plinth_path)?;
        let loaded = Project::load_from_path(&plinth_path)?;
        assert_eq!(loaded.steps.len(), 2);
        assert_eq!(loaded.metadata.title, "E2E Test Assembly");

        // 4. Step PNGs + Typst A4 PDF compilation
        let pixels = vec![240_u8; 4 * 4 * 4];
        for idx in 0..loaded.steps.len() {
            let png_path = tmp_dir.join(format!("step_{:02}.png", idx + 1));
            let file = File::create(&png_path)?;
            let mut enc = png::Encoder::new(BufWriter::new(file), 4, 4);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&pixels)?;
        }
        let typ_src =
            typst_template::generate_typst_document(&loaded, &imported.mesh.parts, "2026-12-18");
        let out_pdf = tmp_dir.join("manual.pdf");
        compile_typst_embedded(&tmp_dir, typ_src, &out_pdf)?;

        let pdf_bytes = std::fs::read(&out_pdf)?;
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert!(pdf_bytes.starts_with(b"%PDF-"));
        assert!(pdf_bytes.len() > 1000);
        Ok(())
    }
}
