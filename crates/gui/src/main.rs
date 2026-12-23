//! Imagnito, the desktop app. `Imagnito <files>` opens with those files.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod media;
mod platform;
mod theme;
mod tiles;
mod view;

use std::path::PathBuf;

use eframe::egui::{SystemTheme, ViewportBuilder, ViewportCommand, vec2};

fn main() -> eframe::Result {
    platform::set_app_id();
    let mut viewport = ViewportBuilder::default()
        .with_title("Imagnito")
        .with_app_id("imagnito")
        .with_min_inner_size(vec2(900.0, 600.0))
        .with_inner_size(vec2(1240.0, 800.0));
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/Imagnito.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native(
        "Imagnito",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            let [r, g, b, _] = theme::ROOM.to_array();
            platform::blend_title_bar(cc, [r, g, b]);
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::SetTheme(SystemTheme::Dark));
            let settings = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
            let mut app = app::App::new(cc.egui_ctx.clone(), settings);
            let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
            if !files.is_empty() {
                app.open_files(files, true);
            }
            Ok(Box::new(view::View { app }))
        }),
    )
}
