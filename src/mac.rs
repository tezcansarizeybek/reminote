//! Finder'dan açılan uygulama kabuğun yollarını görmez. İstemciler bulunabilsin diye açılışta eklenir.
use std::{
    ffi::OsString,
    path::PathBuf,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const MARK: &str = "__AIMECE_YOL__";

/// Başka iş parçacığı açılmadan, `main` içinde ilk iş olarak çağrılır.
pub fn find_programs() {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let usual = [
        ".local/bin",
        ".opencode/bin",
        ".bun/bin",
        ".npm-global/bin",
        ".volta/bin",
        ".cargo/bin",
    ];
    let mut paths: Vec<PathBuf> = shell_path()
        .or_else(|| std::env::var_os("PATH"))
        .map(|all| std::env::split_paths(&all).collect())
        .unwrap_or_default();
    let more = home
        .iter()
        .flat_map(|home| usual.map(|folder| home.join(folder)))
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    for folder in more {
        if !paths.contains(&folder) {
            paths.push(folder);
        }
    }
    if let Ok(all) = std::env::join_paths(paths) {
        // Bu noktada tek iş parçacığı vardır.
        unsafe { std::env::set_var("PATH", all) };
    }
}

/// Giriş kabuğunun yolu. Kabuk ayarları takılırsa beklenmez.
fn shell_path() -> Option<OsString> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let script = format!("printf '%s%s%s' {MARK} \"$PATH\" {MARK}");
    let file = tempfile::NamedTempFile::new().ok()?;
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(file.reopen().ok()?)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(4) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let text = std::fs::read_to_string(file.path()).ok()?;
    let path = text.split(MARK).nth(1)?;
    path.contains('/').then(|| path.into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn login_shell_gives_a_usable_path() {
        if let Some(path) = super::shell_path() {
            assert!(std::env::split_paths(&path).any(|folder| folder == *"/usr/bin"));
        }
    }
}
