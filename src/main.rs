//! Entry point for `plinth.exe`.

mod app;
mod cad;
mod export;
mod i18n;
mod project;
mod render;
mod ui;
mod updater;

use anyhow::{Result, anyhow};

fn main() -> Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Plinth")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 640.0])
            .with_maximized(true),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Plinth",
        native_options,
        Box::new(|cc| Ok(Box::new(app::PlinthApp::new(cc)))),
    )
    .map_err(|err| anyhow!("failed to start Plinth GUI: {err}"))
}
