//! Offscreen batch rendering and Typst A4 PDF manual compilation.

use std::path::PathBuf;

/// Configuration for exporting an assembly manual to PDF.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PdfExportRequest {
    pub output_path: PathBuf,
    pub image_width: u32,
    pub image_height: u32,
}

impl Default for PdfExportRequest {
    fn default() -> Self {
        Self {
            output_path: PathBuf::from("manual.pdf"),
            image_width: 1920,
            image_height: 1080,
        }
    }
}
