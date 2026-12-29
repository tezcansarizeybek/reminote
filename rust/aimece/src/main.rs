#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod browser;
mod chat;
mod chat_view;
mod clients;
mod cloud;
mod commands;
mod hands;
mod import;
#[cfg(target_os = "macos")]
mod mac;
mod memory;
mod model;
mod office;
mod org;
mod panes;
mod plugins;
mod providers;
mod router;
mod run;
mod scene;
mod tools;
mod ui;
mod workspace;

fn main() -> memory::Result<()> {
    // İstemciler araçlara bu uygulamanın kendisi üzerinden bağlanır, pencere açılmaz.
    if std::env::args().nth(1).as_deref() == Some(chat::BRIDGE_ARGUMENT) {
        return chat::bridge();
    }
    #[cfg(target_os = "macos")]
    mac::find_programs();
    let folder = memory::data_folder()?;
    let instance = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(folder.join("office.lock"))?;
    instance
        .try_lock()
        .map_err(|_| "AImece zaten açık veya veri dizini kilitlenemedi")?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .unwrap_or_default(),
            )
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([740.0, 540.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "AImece",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, folder)))),
    )
    .map_err(|error| error.to_string().into());
    drop(instance);
    result
}
