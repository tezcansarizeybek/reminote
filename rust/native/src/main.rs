#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let kind = std::env::args().nth(1).unwrap_or_default();
    if let Err(error) = reminote_native::run(&kind, std::env::args_os().nth(2).map(Into::into)) {
        eprintln!("{kind}: {error}");
        std::process::exit(1);
    }
}
