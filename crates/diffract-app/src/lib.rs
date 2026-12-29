//! The Diffract desktop app.

mod app;
mod chrome;
mod code;
mod editor;
mod format;
mod model;
mod report;
mod settings;
mod sidebar;
mod task;
mod theme;
mod views;
mod widgets;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, Context as _};
use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
use eframe::wgpu::{DeviceDescriptor, MemoryHints};

use app::{App, Start};
use settings::SettingsFile;

/// Open the window and stay until it is closed.
pub fn run(files: Vec<PathBuf>) -> anyhow::Result<()> {
    let icon = include_bytes!("../assets/icon.png");
    let icon = eframe::icon_data::from_png_bytes(icon).context("the icon cannot be read")?;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Diffract — JSON Compare")
            .with_app_id("diffract")
            .with_icon(icon)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        centered: true,
        wgpu_options: graphics(),
        ..Default::default()
    };
    let start = Start {
        files,
        settings: SettingsFile::default_path(),
        smoke_file: std::env::var_os("DIFFRACT_SMOKE_FILE").map(PathBuf::from),
    };
    let create = |cc: &eframe::CreationContext| -> Result<Box<dyn eframe::App>, _> {
        Ok(Box::new(App::new(&cc.egui_ctx, start)))
    };
    // The error is not `Send`, which `anyhow` needs.
    eframe::run_native("Diffract", options, Box::new(create)).map_err(|error| anyhow!("{error}"))
}

/// The graphics card's driver sets aside a lot of memory for speed that this
/// app does not need.
fn graphics() -> WgpuConfiguration {
    let mut graphics = WgpuConfiguration::default();
    if let WgpuSetup::CreateNew(setup) = &mut graphics.wgpu_setup {
        let usual = Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = Arc::new(move |adapter| DeviceDescriptor {
            memory_hints: MemoryHints::MemoryUsage,
            ..usual(adapter)
        });
    }
    graphics
}
