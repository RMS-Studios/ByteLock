//! ByteLock desktop app.
//!
//! `bytelock-gui [paths...]` opens the window; a single .blk path opens on
//! the Unlock tab, anything else is added to the Lock list.
//! Test hook: `bytelock-gui --screenshot out.png [--key K] [--fake-update] [paths...]`
//! renders the window, saves a PNG and exits. `--fake-update` shows the
//! update prompt as if a newer build had been released.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut paths = Vec::new();
    let mut shot = None;
    let mut key = None;
    let mut fake_update = false;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--screenshot") => shot = args.next().map(PathBuf::from),
            Some("--key") => key = args.next().and_then(|k| k.into_string().ok()),
            Some("--fake-update") => fake_update = true,
            _ => paths.push(PathBuf::from(a)),
        }
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(format!("ByteLock ({})", bytelock_core::build_info::short()))
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../../assets/icon/bytelock-256.png"
                ))
                .expect("bundled icon is a valid PNG"),
            )
            .with_inner_size([640.0, 720.0])
            .with_min_inner_size([480.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "ByteLock",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, paths, shot, key, fake_update)))),
    )
}
