// The site's address comes from REMINOTE_SITE, else from VITE_SITE_URL in web/.env.production.
fn main() {
    let env = "../../web/.env.production";
    println!("cargo:rerun-if-env-changed=REMINOTE_SITE");
    println!("cargo:rerun-if-changed={env}");
    let site = std::env::var("REMINOTE_SITE").ok().or_else(|| {
        let text = std::fs::read_to_string(env).ok()?;
        let line = text
            .lines()
            .find_map(|l| l.strip_prefix("VITE_SITE_URL="))?;
        Some(line.trim().trim_end_matches('/').to_owned())
    });
    match site.filter(|s| !s.is_empty()) {
        Some(site) => println!("cargo:rustc-env=REMINOTE_SITE={site}"),
        None if std::env::var("PROFILE").as_deref() == Ok("release") => {
            panic!("Set VITE_SITE_URL in web/.env.production or REMINOTE_SITE")
        }
        None => {}
    }
    tauri_build::build()
}
