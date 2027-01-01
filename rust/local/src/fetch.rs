//! Fetches the models from who publishes them, once and only when they are asked for, and checks them.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufReader, Write},
    path::Path,
    time::Duration,
};

pub struct Package {
    url: &'static str,
    sha256: &'static str,
    size: u64,
    /// What to keep of an archive; the file itself when there is only one.
    files: &'static [&'static str],
}
pub const PICTURE: &[Package] = &[
    Package {
        url: "https://github.com/GreatV/oar-ocr/releases/download/v0.3.0/pp-ocrv5_mobile_det.onnx",
        sha256: "1eb7b4f7ab657ebd1c66d5f79bca7497f29768a2e3c15e52daecbba1a8e4a039",
        size: 4_826_518,
        files: &["pp-ocrv5_mobile_det.onnx"],
    },
    Package {
        url: "https://github.com/GreatV/oar-ocr/releases/download/v0.3.0/latin_pp-ocrv5_mobile_rec.onnx",
        sha256: "e3a6bfeea1c8a01d6fccfd480a0bd363fd907f8c65931e228bb2736f5c3e142f",
        size: 8_069_614,
        files: &["latin_pp-ocrv5_mobile_rec.onnx"],
    },
];
pub const SPEECH: &[Package] = &[Package {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-base.tar.bz2",
    sha256: "911b2083efd7c0dca2ac3b358b75222660dc09fb716d64fbfc417ba6c99ff3de",
    size: 207_557_382,
    files: &[
        "base-encoder.int8.onnx",
        "base-decoder.int8.onnx",
        "base-tokens.txt",
    ],
}];
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn is_there(p: &Package, dir: &Path) -> bool {
    p.files.iter().all(|f| dir.join(f).is_file())
}
/// Megabytes still to be fetched.
pub fn missing(packages: &[Package], dir: &Path) -> u64 {
    let size: u64 = packages
        .iter()
        .filter(|p| !is_there(p, dir))
        .map(|p| p.size)
        .sum();
    size.div_ceil(1_000_000)
}
/// Puts what is missing into `dir`. A file is either whole there or not at all.
pub async fn fetch(
    packages: &'static [Package],
    dir: &Path,
    progress: impl Fn(f64),
) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(err)?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(120))
        .build()
        .map_err(err)?;
    let wanted: Vec<&'static Package> = packages.iter().filter(|p| !is_there(p, dir)).collect();
    let total: u64 = wanted.iter().map(|p| p.size).sum();
    let mut done = 0;
    for p in wanted {
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        let mut res = client.get(p.url).send().await.map_err(err)?;
        if !res.status().is_success() {
            return Err(format!("download: {}", res.status().as_u16()));
        }
        let (mut hash, mut size) = (Sha256::new(), 0);
        while let Some(chunk) = res.chunk().await.map_err(err)? {
            hash.update(&chunk);
            file.write_all(&chunk).map_err(err)?;
            size += chunk.len() as u64;
            if size > p.size {
                return Err("download: too large".into());
            }
            progress(((done + size) as f64 / total as f64).min(0.99));
        }
        done += size;
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != p.sha256 {
            return Err("download: checksum".into());
        }
        let to = dir.to_owned();
        let unpack = move || {
            if let [name] = p.files {
                return file.persist(to.join(name)).map(drop).map_err(err);
            }
            let packed = BufReader::new(file.reopen().map_err(err)?);
            let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(packed));
            for entry in tar.entries().map_err(err)? {
                let mut entry = entry.map_err(err)?;
                let path = entry.path().map_err(err)?.into_owned();
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default();
                if p.files.contains(&name) {
                    let mut out = tempfile::NamedTempFile::new_in(&to).map_err(err)?;
                    std::io::copy(&mut entry, &mut out).map_err(err)?;
                    out.persist(to.join(name)).map_err(err)?;
                }
            }
            Ok(())
        };
        tokio::task::spawn_blocking(unpack).await.map_err(err)??;
        if !is_there(p, dir) {
            return Err("download: incomplete".into());
        }
    }
    progress(1.);
    Ok(())
}
#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "fetches 13 MB"]
    async fn the_picture_models() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(super::missing(super::PICTURE, dir.path()), 13);
        super::fetch(super::PICTURE, dir.path(), |_| {})
            .await
            .unwrap();
        assert_eq!(super::missing(super::PICTURE, dir.path()), 0);
    }
    #[tokio::test]
    #[ignore = "fetches 208 MB"]
    async fn the_speech_model() {
        let dir = tempfile::tempdir().unwrap();
        super::fetch(super::SPEECH, dir.path(), |_| {})
            .await
            .unwrap();
        assert_eq!(super::missing(super::SPEECH, dir.path()), 0);
    }
}
