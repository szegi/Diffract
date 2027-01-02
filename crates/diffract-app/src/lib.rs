//! The Diffract desktop app.

mod app;
mod chrome;
mod code;
mod crash;
mod editor;
mod format;
mod model;
mod replace;
mod report;
mod settings;
mod sidebar;
mod task;
mod theme;
mod views;
mod widgets;

use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, bail, Context as _};
use eframe::egui::ViewportBuilder;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
use eframe::wgpu::{DeviceDescriptor, MemoryHints};

use app::{App, Start};

/// Open the window and stay until it is closed.
pub fn run(files: Vec<PathBuf>) -> anyhow::Result<()> {
    let folder = settings::folder();
    let report = folder.as_ref().map(|folder| folder.join("crash.txt"));
    if let Some(report) = &report {
        crash::install(report.clone());
    }
    // Nothing of the app is used after a panic.
    let result = panic::catch_unwind(AssertUnwindSafe(|| open(files, folder)));
    let Ok(result) = result else {
        let mut message = "Diffract stopped unexpectedly. Documents that were not saved are back when you start it again.".to_string();
        if let Some(report) = report {
            message += &format!("\n\nWhat happened is written in {}", report.display());
        }
        bail!(message);
    };
    result.context("Diffract could not start")
}

fn open(files: Vec<PathBuf>, folder: Option<PathBuf>) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    prefer_x11_on_wsl();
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
        settings: folder.as_ref().map(|folder| folder.join("settings.json")),
        recovery: folder.map(|folder| folder.join("recovery")),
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

/// The Wayland server that shows Linux windows on Windows (WSLg) keeps drawing
/// the old frame of a window that was maximized. With X11 it draws the frames
/// itself and leaves nothing behind.
///
/// The variables are removed because the window and the clipboard both look at
/// them. That is only safe before other threads start.
#[cfg(target_os = "linux")]
fn prefer_x11_on_wsl() {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if is_set("WSL_DISTRO_NAME") && is_set("DISPLAY") {
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::remove_var("WAYLAND_SOCKET");
    }
}
