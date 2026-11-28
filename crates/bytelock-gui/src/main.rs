//! ByteLock desktop app.
//!
//! `bytelock-gui [paths...]` opens the window; a single .blk path opens on
//! the Unlock tab, anything else is added to the Lock list.
//! Test hook: `bytelock-gui --screenshot out.png [--key K] [paths...]`
//! renders the window, saves a PNG and exits.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut paths = Vec::new();
    let mut shot = None;
    let mut key = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--screenshot") => shot = args.next().map(PathBuf::from),
            Some("--key") => key = args.next().and_then(|k| k.into_string().ok()),
            _ => paths.push(PathBuf::from(a)),
        }
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("ByteLock")
            .with_inner_size([640.0, 720.0])
            .with_min_inner_size([480.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "ByteLock",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, paths, shot, key)))),
    )
}
