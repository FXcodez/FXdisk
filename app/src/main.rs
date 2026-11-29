#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod model;
mod scanner;
mod theme;
mod treemap;
mod ui;

use eframe::egui;
use std::path::PathBuf;

fn load_window_icon() -> Option<egui::IconData> {
    let png_bytes = include_bytes!("../assets/icons/FXdisk_icon.png");
    let img = image::load_from_memory(png_bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut screenshot_path: Option<PathBuf> = None;
    let mut initial_scan: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--screenshot" => {
                if let Some(p) = args.next() {
                    screenshot_path = Some(PathBuf::from(p));
                }
            }
            "--scan" => {
                if let Some(p) = args.next() {
                    initial_scan = Some(PathBuf::from(p));
                }
            }
            other => {
                if initial_scan.is_none() && !other.starts_with('-') {
                    let p = PathBuf::from(other);
                    if p.exists() {
                        initial_scan = Some(p);
                    }
                }
            }
        }
    }

    let is_screenshot = screenshot_path.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1380.0, 880.0])
        .with_min_inner_size([1024.0, 640.0])
        .with_title("FXdisk — Disk Space Analyzer");

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    if is_screenshot {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "FXdisk",
        options,
        Box::new(move |cc| Ok(Box::new(ui::FXtreeApp::new(cc, initial_scan, screenshot_path)))),
    )
}
