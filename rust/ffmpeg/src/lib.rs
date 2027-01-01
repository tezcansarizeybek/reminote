//! Fetches FFmpeg from its publisher when the user agrees to it, and checks it against the hash below. It is not
//! shipped with the app. Both desktop apps keep it in the same folder.
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

pub type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
struct Package {
    url: &'static str,
    sha256: &'static str,
    size: u64,
    files: &'static [&'static str],
}
const PACKAGES: &[Package] = if cfg!(windows) {
    &[Package {
        url: "https://github.com/GyanD/codexffmpeg/releases/download/9.0.2/ffmpeg-9.0.2-essentials_build.zip",
        sha256: "60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba",
        size: 114_768_076,
        files: &["ffmpeg.exe", "ffprobe.exe"],
    }]
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    &[
        Package {
            url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-arm64.gz",
            sha256: "8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa",
            size: 19_246_198,
            files: &["ffmpeg"],
        },
        Package {
            url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffprobe-darwin-arm64.gz",
            sha256: "d986a8ec7b030899fe66a8a288ed809a3543338705a3ce178cfb85869c5d80be",
            size: 19_207_077,
            files: &["ffprobe"],
        },
    ]
} else {
    // Elsewhere the system's own package is the safer one.
    &[]
};
/// Megabytes to fetch, or nothing where the user has to install FFmpeg themselves.
pub fn download_size() -> Option<u64> {
    (!PACKAGES.is_empty()).then(|| PACKAGES.iter().map(|p| p.size).sum::<u64>() / 1_000_000)
}

/// A program without a console window of its own.
pub fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null());
    c
}

/// Windows and macOS both bring a tar that reads ZIP files.
pub fn tar() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()))
            .join("System32\\tar.exe")
    } else if Path::new("/usr/bin/bsdtar").exists() {
        "/usr/bin/bsdtar".into()
    } else {
        "/usr/bin/tar".into()
    }
}

pub async fn install(own: &Path, stop: &AtomicBool, progress: impl Fn(f64)) -> Result<()> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(20))
        .read_timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(err)?;
    let parent = own.parent().ok_or("No folder")?;
    std::fs::create_dir_all(parent).map_err(err)?;
    let stage = tempfile::tempdir_in(parent).map_err(err)?;
    let total: u64 = PACKAGES.iter().map(|p| p.size).sum();
    let mut done = 0;
    for (i, p) in PACKAGES.iter().enumerate() {
        let archive = stage.path().join(format!("{i}.zip"));
        let mut res = client.get(p.url).send().await.map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("download: {}", res.status().as_u16()));
        }
        let (mut hash, mut file) = (Sha256::new(), std::fs::File::create(&archive).map_err(err)?);
        while let Some(chunk) = res.chunk().await.map_err(err)? {
            if stop.load(Relaxed) {
                return Err("cancelled".into());
            }
            hash.update(&chunk);
            file.write_all(&chunk).map_err(err)?;
            done += chunk.len() as u64;
            if done > total * 3 {
                return Err("download: too large".into());
            }
            progress((done as f64 / total as f64).min(0.97));
        }
        drop(file);
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != p.sha256 {
            return Err("download: checksum".into());
        }
        let out = stage.path().join(format!("{i}"));
        std::fs::create_dir(&out).map_err(err)?;
        let ok = if p.url.ends_with(".gz") {
            // The program alone, packed.
            let packed = out.join(format!("{}.gz", p.files[0]));
            std::fs::rename(&archive, &packed).map_err(err)?;
            command(Path::new("/usr/bin/gunzip")).arg(&packed).status()
        } else {
            command(&tar())
                .arg("-xf")
                .arg(&archive)
                .arg("-C")
                .arg(&out)
                .status()
        }
        .map_err(err)?;
        if !ok.success() {
            return Err("download: archive".into());
        }
        for name in p.files {
            let from = find_file(&out, name, 4).ok_or("download: incomplete")?;
            std::fs::create_dir_all(own).map_err(err)?;
            let to = own.join(name);
            let _ = std::fs::remove_file(&to);
            std::fs::rename(from, &to).map_err(err)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755))
                    .map_err(err)?;
            }
        }
        if let Some(licence) = find_file(&out, "LICENSE", 3) {
            let _ = std::fs::copy(licence, own.join("FFmpeg-LICENSE.txt"));
        }
    }
    let program = own.join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
    let works = command(&program)
        .arg("-version")
        .stdout(Stdio::null())
        .status();
    if !works.is_ok_and(|s| s.success()) {
        return Err("download: does not start".into());
    }
    progress(1.);
    Ok(())
}
fn find_file(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let list: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    list.iter()
        .find(|e| e.file_name() == name && e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .or_else(|| {
            (depth > 0).then_some(())?;
            list.iter()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .find_map(|e| find_file(&e.path(), name, depth - 1))
        })
}
