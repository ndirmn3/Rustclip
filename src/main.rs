#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod store;
mod text;
mod ui;
mod win;

use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

fn main() -> eframe::Result {
    let background = std::env::args().any(|a| a == "--background");
    if !background && install::offer_install() {
        return Ok(());
    }
    if win::already_running(!background) {
        return Ok(());
    }

    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("Rustclip");
    let log = dir.join("crash.log");
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write(&log, format!("{}\n{info}\n", chrono::Local::now()));
    }));
    let store = Arc::new(Mutex::new(store::Store::open(dir)));
    let settings = win::lock(&store).settings.clone();
    win::set_shortcut(settings.shortcut);
    win::set_enabled(settings.enabled);
    win::set_run_at_login(settings.start_at_login);

    let (recorded_tx, recorded_rx) = mpsc::channel();
    win::init(store.clone(), recorded_tx);
    win::spawn_hook();
    win::spawn_tray();
    install::spawn_updater(store.clone());

    let icon = image::load_from_memory(include_bytes!("../assets/rustclip.png")).expect("bundled icon").into_rgba8();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Rustclip")
            .with_inner_size([1000.0, 640.0])
            .with_min_inner_size([700.0, 420.0])
            .with_decorations(false)
            .with_visible(false)
            .with_icon(eframe::egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() }),
        ..Default::default()
    };
    eframe::run_native(
        "Rustclip",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, store, recorded_rx, !background)))),
    )
}
