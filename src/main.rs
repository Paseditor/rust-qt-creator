mod app;
mod build;
#[allow(dead_code)] // consumed by the debug panel (Task 2)
mod debug;
mod designer;
mod editor;
mod lsp;
mod model;
mod project;
mod settings;
mod theme;
mod ui;
mod win32;
mod workspace;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 824.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("Frame"),
        ..Default::default()
    };

    eframe::run_native(
        "Frame",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(app::FrameApp::new()))
        }),
    )
}
