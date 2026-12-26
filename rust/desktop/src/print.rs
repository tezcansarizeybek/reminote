//! Makes PDF files: pages through the Chromium browser that is on the computer anyway, Office files
//! through LibreOffice where it is installed. Both work without a window, on a profile of their own.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

const PAGE_LIMIT: Duration = Duration::from_secs(60);
const OFFICE_LIMIT: Duration = Duration::from_secs(150);

fn browser() -> Option<PathBuf> {
    if cfg!(windows) {
        programs(&[
            r"Microsoft\Edge\Application\msedge.exe",
            r"Google\Chrome\Application\chrome.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
        ])
    } else if cfg!(target_os = "macos") {
        applications(&[
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "Brave Browser.app/Contents/MacOS/Brave Browser",
            "Chromium.app/Contents/MacOS/Chromium",
        ])
    } else {
        on_path(&[
            "google-chrome-stable",
            "google-chrome",
            "microsoft-edge-stable",
            "microsoft-edge",
            "brave-browser",
            "chromium",
            "chromium-browser",
        ])
    }
}
fn office() -> Option<PathBuf> {
    if cfg!(windows) {
        programs(&[r"LibreOffice\program\soffice.exe"])
    } else if cfg!(target_os = "macos") {
        applications(&["LibreOffice.app/Contents/MacOS/soffice"])
    } else {
        on_path(&["soffice", "libreoffice"])
    }
}
fn programs(names: &[&str]) -> Option<PathBuf> {
    let roots = [
        "ProgramFiles(x86)",
        "ProgramFiles",
        "ProgramW6432",
        "LOCALAPPDATA",
    ];
    let roots: Vec<_> = roots.iter().filter_map(std::env::var_os).collect();
    first(names, &roots.iter().map(PathBuf::from).collect::<Vec<_>>())
}
fn applications(names: &[&str]) -> Option<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(Path::new(&home).join("Applications"));
    }
    first(names, &roots)
}
fn on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    first(names, &std::env::split_paths(&path).collect::<Vec<_>>())
}
fn first(names: &[&str], roots: &[PathBuf]) -> Option<PathBuf> {
    let found = |n: &&str| {
        let mut places = roots.iter().filter(|r| r.is_absolute()).map(|r| r.join(n));
        places.find(|p| p.is_file())
    };
    names.iter().find_map(found)
}

pub fn available() -> bool {
    browser().is_some()
}
pub fn office_available() -> bool {
    office().is_some()
}

/// Prints one page of HTML that needs no other file.
pub async fn html_to_pdf(html: &str, out: &Path) -> Result<()> {
    let program = browser().ok_or("print: no browser")?;
    let (html, out) = (html.to_owned(), out.to_owned());
    blocking(move || {
        let job = Job::new()?;
        let (page, pdf) = (job.path("page.html"), job.path("page.pdf"));
        fs::write(&page, html).map_err(err)?;
        let address = url::Url::from_file_path(&page).map_err(|_| "print: failed")?;
        let mut command = Command::new(program);
        command
            .args([
                "--headless=new",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-sync",
                "--disable-background-networking",
                "--disable-component-update",
                "--mute-audio",
                "--disable-pdf-tagging",
                // No name leads anywhere, and neither does an address.
                "--host-resolver-rules=MAP * ~NOTFOUND",
                "--proxy-server=http://127.0.0.1:9",
                "--proxy-bypass-list=<-loopback>",
                "--no-pdf-header-footer",
            ])
            .arg(flag("--user-data-dir=", &job.path("profile")))
            .arg(flag("--print-to-pdf=", &pdf))
            .arg(address.as_str());
        run(command, PAGE_LIMIT)?;
        deliver(&pdf, &out)
    })
    .await
}

/// Converts a Word, Excel, PowerPoint, OpenDocument or RTF file the way LibreOffice prints it.
pub async fn office_to_pdf(input: &Path, out: &Path) -> Result<()> {
    let program = office().ok_or("print: no office")?;
    let (input, out) = (input.to_owned(), out.to_owned());
    blocking(move || {
        let job = Job::new()?;
        let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("");
        let ext = ext.to_ascii_lowercase();
        let known = [
            "docx", "doc", "odt", "rtf", "pptx", "ppt", "odp", "xlsx", "xls", "ods",
        ];
        if !known.contains(&ext.as_str()) {
            return Err("print: unknown type".into());
        }
        // A copy, so that no lock file appears beside the original.
        let source = job.path(&format!("source.{ext}"));
        fs::copy(&input, &source).map_err(err)?;
        let user = job.path("profile").join("user");
        fs::create_dir_all(&user).map_err(err)?;
        fs::write(user.join("registrymodifications.xcu"), OFFICE_SETTINGS).map_err(err)?;
        let profile = url::Url::from_directory_path(job.path("profile"));
        let profile = profile.map_err(|_| "print: failed")?;
        let mut command = Command::new(program);
        command
            .arg(format!("-env:UserInstallation={}", profile.as_str()))
            .args([
                "--headless",
                "--nologo",
                "--nodefault",
                "--nolockcheck",
                "--norestore",
                "--convert-to",
                "pdf",
                "--outdir",
            ])
            .arg(job.path("out"))
            .arg(&source);
        run(command, OFFICE_LIMIT)?;
        deliver(&job.path("out").join("source.pdf"), &out)
    })
    .await
}
/// Macros never run and links to other files are not followed (after Nashi, OfficeDocuments).
const OFFICE_SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry"><item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop></item><item oor:path="/org.openoffice.Office.Common/Load"><prop oor:name="UpdateLinkMode" oor:op="fuse"><value>0</value></prop></item><item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>2</value></prop></item></oor:items>
"#;

async fn blocking(work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(err)?
}
fn flag(name: &str, value: &Path) -> std::ffi::OsString {
    let mut flag = std::ffi::OsString::from(name);
    flag.push(value);
    flag
}

/// A folder only this user can read, gone with everything in it when the work ends.
struct Job(Option<tempfile::TempDir>);
impl Job {
    fn new() -> Result<Self> {
        let dir = tempfile::Builder::new().prefix("reminote-print-").tempdir();
        Ok(Self(Some(dir.map_err(err)?)))
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.as_ref().expect("in use").path().join(name)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        let Some(dir) = self.0.take() else { return };
        let path = dir.keep();
        // The last helpers of a browser hold their files a moment longer.
        for _ in 0..25 {
            if fs::remove_dir_all(&path).is_ok() || !path.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn run(mut command: Command, limit: Duration) -> Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn().map_err(err)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            // What was made tells more than the exit code.
            Ok(Some(_)) => return Ok(()),
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                stop(&mut child);
                return Err("print: timed out".into());
            }
            Err(e) => {
                stop(&mut child);
                return Err(err(e));
            }
        }
    }
}
/// Ends the program with everything it started.
fn stop(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
        let _ = Command::new(Path::new(&root).join("System32\\taskkill.exe"))
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(unix)]
    {
        let _ = Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}
fn deliver(pdf: &Path, out: &Path) -> Result<()> {
    let bytes = fs::read(pdf).map_err(|_| "print: failed")?;
    if !bytes.starts_with(b"%PDF-") {
        return Err("print: failed".into());
    }
    fs::write(out, bytes).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_programs_only_in_absolute_places() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("b"), "").unwrap();
        fs::create_dir(dir.path().join("a")).unwrap();
        let roots = [PathBuf::from("."), dir.path().to_owned()];
        assert_eq!(first(&["a", "b"], &roots), Some(dir.path().join("b")));
        assert_eq!(first(&["b"], &roots[..1]), None);
    }
    #[test]
    fn stops_what_takes_too_long() {
        let mut slow = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
        if cfg!(windows) {
            slow.args(["-n", "30", "127.0.0.1"]);
        } else {
            slow.arg("30");
        }
        let start = Instant::now();
        let result = run(slow, Duration::from_millis(300));
        assert_eq!(result, Err("print: timed out".into()));
        assert!(start.elapsed() < Duration::from_secs(10));
    }
    #[test]
    fn delivers_nothing_but_pdf_and_cleans_up() {
        let job = Job::new().unwrap();
        let (made, out) = (job.path("x.pdf"), job.path("out.pdf"));
        assert!(deliver(&made, &out).is_err());
        fs::write(&made, "<html>").unwrap();
        assert!(deliver(&made, &out).is_err() && !out.exists());
        fs::write(&made, "%PDF-1.7").unwrap();
        assert!(deliver(&made, &out).is_ok() && out.exists());
        let folder = job.path("");
        drop(job);
        assert!(!folder.exists());
    }
}
