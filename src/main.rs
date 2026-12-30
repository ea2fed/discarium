//! Discarium — aplicación gráfica de preservación de soportes ópticos.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Discarium")
            .with_app_id("discarium")
            .with_inner_size([1000.0, 760.0])
            .with_min_inner_size([680.0, 520.0])
            .with_icon(ui::icon::window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Discarium",
        options,
        Box::new(|cc| Ok(Box::new(ui::app::DiscariumApp::new(cc)))),
    )
}
