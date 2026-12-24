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

fn install_crash_logger() {
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("Strata Explorer encountered an unexpected error:\n\n{info}\n");
        let log_path = std::env::temp_dir().join("strata-explorer-crash.log");
        let _ = std::fs::write(&log_path, &msg);
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            let text: Vec<u16> = format!(
                "{msg}\nLog saved to: {}",
                log_path.to_string_lossy()
            )
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
            let title: Vec<u16> = "Strata Explorer Error"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            unsafe {
                MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            }
        }
    }));
}

fn main() -> eframe::Result<()> {
    install_crash_logger();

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
