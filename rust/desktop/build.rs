fn main() {
    println!("cargo:rerun-if-env-changed=REMINOTE_SITE");
    tauri_build::build()
}
