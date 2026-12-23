#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod classifier;
mod file_types;
mod icons;
mod magic;
mod model;
mod preview;
mod recycle;
mod scanner;
mod theme;
mod transfer;
mod win_api;

use app::StrataApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Strata Explorer")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "strata-explorer",
        options,
        Box::new(|cc| Ok(Box::new(StrataApp::new(cc)))),
    )
}
