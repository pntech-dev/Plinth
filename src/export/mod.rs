//! Offscreen batch rendering and Typst A4 PDF manual compilation.

pub mod typst_template;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use anyhow::{Context, Result};
use typst_as_lib::TypstEngine;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;

use crate::project::Project;
use crate::render::ViewportPalette;
use crate::render::mesh::{PartInfo, SceneMesh};
use crate::render::offscreen::OffscreenStepRenderer;

const EXPORT_WIDTH: u32 = 1920;
const EXPORT_HEIGHT: u32 = 1080;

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

    let renderer = OffscreenStepRenderer::new_supersampled(
        device,
        queue,
        mesh,
        palette,
        EXPORT_WIDTH,
        EXPORT_HEIGHT,
        2,
    );

    let total = project.steps.len();
    for (idx, step) in project.steps.iter().enumerate() {
        on_status(format!("Rendering step {}/{total}...", idx + 1));
        let png_path = work_dir.join(format!("step_{:02}.png", idx + 1));
        renderer.render_step_to_png(step, parts, &png_path)?;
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
}
