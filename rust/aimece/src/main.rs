#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod browser;
mod chat;
mod chat_view;
mod clients;
mod cloud;
mod commands;
#[cfg(windows)]
mod embed;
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

/// Açık olan pencereyi öne getirir.
#[cfg(windows)]
fn show_open_window() -> bool {
    use windows_sys::{
        Win32::UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
        },
        w,
    };
    // Sınıf adı winit'indir, aynı başlıklı bir klasör penceresi karışmasın.
    unsafe {
        let window = FindWindowW(w!("Window Class"), w!("AImece"));
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
    true
}

fn main() -> memory::Result<()> {
    // İstemciler araçlara bu uygulamanın kendisi üzerinden bağlanır, pencere açılmaz.
    if std::env::args().nth(1).as_deref() == Some(chat::BRIDGE_ARGUMENT) {
        return chat::bridge();
    }
    #[cfg(target_os = "macos")]
    mac::find_programs();
    #[cfg(windows)]
    let embedded = embed::requested();
    #[cfg(not(windows))]
    let embedded = false;
    let folder = memory::data_folder()?;
    let instance = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(folder.join("office.lock"))?;
    if instance.try_lock().is_err() {
        #[cfg(windows)]
        if embedded {
            std::process::exit(embed::BUSY);
        }
        #[cfg(windows)]
        if show_open_window() {
            return Ok(());
        }
        return Err("AImece zaten açık veya veri dizini kilitlenemedi".into());
    }
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                .unwrap_or_default(),
        )
        .with_inner_size([1280.0, 720.0]);
    let options = eframe::NativeOptions {
        viewport: if embedded {
            // Reminote'a bağlanana kadar ekranın dışında durur.
            viewport
                .with_position([-20000.0, -20000.0])
                .with_decorations(false)
                .with_taskbar(false)
                .with_active(false)
        } else {
            viewport.with_min_inner_size([740.0, 540.0])
        },
        ..Default::default()
    };
    #[cfg(windows)]
    if embedded {
        embed::catch_window();
    }
    let result = eframe::run_native(
        "AImece",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, folder)))),
    )
    .map_err(|error| error.to_string().into());
    drop(instance);
    result
}
