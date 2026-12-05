// DB Napkin: a quick scratchpad for sketching database tables.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod diagram;
mod doc;
mod editor;
mod export;
mod image;
mod lines;
mod mermaid;
mod names;
mod sheet;
mod sql;
mod update;

use std::path::PathBuf;

fn main() -> eframe::Result {
    // `db-napkin some.napkin` opens that file.
    let open_path = std::env::args_os().nth(1).map(PathBuf::from);

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-512.png")).ok();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title(app::APP_NAME)
        .with_app_id(app::APP_ID)
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([640.0, 400.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        app::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::NapkinApp::new(cc, open_path)))),
    )
}
