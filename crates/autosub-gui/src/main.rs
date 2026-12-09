#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use autosub_gui::{load_app_icon, AutosubApp};
use eframe::egui;

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([980.0, 680.0])
        .with_min_inner_size([720.0, 500.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Autosub",
        options,
        Box::new(|cc| Ok(Box::new(AutosubApp::new(cc)))),
    )
}
