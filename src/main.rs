//! Entry point for `plinth.exe`.

mod app;
mod cad;
mod export;
mod i18n;
mod project;
mod render;
mod ui;
mod updater;

use std::sync::Arc;

use anyhow::{Result, anyhow};
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};

fn main() -> Result<()> {
    let wgpu_options = WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(WgpuSetupCreateNew {
            device_descriptor: Arc::new(|adapter| wgpu::DeviceDescriptor {
                label: Some("plinth_wgpu_device"),
                required_features: wgpu::Features::empty(),
                required_limits: adapter.limits(),
                memory_hints: wgpu::MemoryHints::Performance,
            }),
            ..Default::default()
        }),
        ..Default::default()
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Plinth")
            .with_min_inner_size([1024.0, 640.0])
            .with_maximized(true),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        ..Default::default()
    };

    eframe::run_native(
        "Plinth",
        native_options,
        Box::new(|cc| Ok(Box::new(app::PlinthApp::new(cc)))),
    )
    .map_err(|err| anyhow!("failed to start Plinth GUI: {err}"))
}
