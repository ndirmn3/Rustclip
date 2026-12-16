// Release builds are GUI apps: no console window pops up.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install; // installing from the downloaded .exe + automatic updates
mod store; // history + settings on disk
mod text; // code colors, Base64, find/replace, path detection
mod ui; // the window
mod win; // clipboard, keyboard hook, tray icon (Win32)

use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

fn main() -> eframe::Result {
    // "--background" is used when Windows starts us at sign-in: stay in the tray.
    let background = std::env::args().any(|a| a == "--background");
    // Started from Downloads (not the installed copy)? Offer to install it.
    if !background && install::offer_install() {
        return Ok(());
    }
    if win::already_running(!background) {
        return Ok(());
    }

    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("Rustclip");
    // If Rustclip ever crashes, leave a note explaining why in crash.log.
    let log = dir.join("crash.log");
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write(&log, format!("{}\n{info}\n", chrono::Local::now()));
    }));
    let store = Arc::new(Mutex::new(store::Store::open(dir)));
    let settings = win::lock(&store).settings.clone();
    win::set_shortcut(settings.shortcut);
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
            .with_visible(false) // shown by win::show_main
            .with_icon(eframe::egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() }),
        ..Default::default()
    };
    eframe::run_native(
        "Rustclip",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, store, recorded_rx, !background)))),
    )
}
