//! "Điền thiệp cưới": macOS app that fills Canva wedding invitations from a customer's message and
//! photos. Each order runs in its own tab; see `demo.rs` for optional start-up pre-fill variables.
mod anim;
mod app;
mod confetti;
mod demo;
mod effects;
mod notify;
mod order_tab;
mod runtime;
mod theme;
mod ui;

fn main() -> eframe::Result {
    notify::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Điền thiệp cưới")
            .with_inner_size(demo::window_size().unwrap_or([1280.0, 860.0]))
            .with_min_inner_size([960.0, 640.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Điền thiệp cưới",
        options,
        Box::new(|cc| {
            let app = app::App::new(cc)?;
            Ok(Box::new(app))
        }),
    )
}
