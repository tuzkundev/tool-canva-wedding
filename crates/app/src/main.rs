fn main() -> eframe::Result {
    eframe::run_native(
        "Điền thiệp cưới",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::<Placeholder>::default())),
    )
}

#[derive(Default)]
struct Placeholder;

impl eframe::App for Placeholder {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| ui.heading("Điền thiệp cưới"));
    }
}
