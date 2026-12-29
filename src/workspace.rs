use crate::{memory::Result, model::Task, org::within};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 400_000;
const MAX_FILES: usize = 6_000;
/// Projenin içindeki gizli klasör. Eski dosyalar burada durur, ajanlar ve git görmez.
pub const HIDDEN: &str = ".aimece";

/// Anahtar, parola veya oturum taşıyan dosya ve klasör adları.
pub fn private(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    // `x.local.json`, `secrets.yaml` gibi kişisel ayarlar kaynak kod değildir.
    let settings = [
        "json",
        "yaml",
        "yml",
        "toml",
        "ini",
        "conf",
        "properties",
        "txt",
    ];
    let private = lower.rsplit_once('.').is_some_and(|(name, ending)| {
        settings.contains(&ending)
            && (name.ends_with(".local")
                || ["secret", "credential", "service-account", "serviceaccount"]
                    .iter()
                    .any(|word| name.contains(word)))
    });
    private
        || lower.starts_with(".env")
        || matches!(
            lower.as_str(),
            ".ssh"
                | ".aws"
                | ".gnupg"
                | "credentials"
                | "secrets"
                | "auth.json"
                | "id_rsa"
                | "id_ed25519"
                | "login data"
        )
        || [
            ".pem",
            ".key",
            ".pfx",
            ".p12",
            ".p8",
            ".env",
            ".jks",
            ".keystore",
            ".ppk",
            ".kdbx",
            ".tfstate",
            ".tfvars",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

pub fn path_key(path: &str) -> Result<String> {
    if path.is_empty() || path.len() > 230 || path.contains('\\') {
        return Err("Göreli ve / ile ayrılmış bir dosya yolu gerekli".into());
    }
    for part in path.split('/') {
        let lower = part.to_ascii_lowercase();
        let stem = lower.split('.').next().unwrap_or("");
        let reserved = matches!(stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
            || ((stem.starts_with("com") || stem.starts_with("lpt"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit());
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || part.starts_with(' ')
            || reserved
            || !part.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || " ._-()[]@+$".contains(c)
                    || (c.is_alphabetic() && !c.is_ascii())
            })
        {
            return Err(format!("Geçersiz dosya yolu: {path}").into());
        }
        let settings = [".git", HIDDEN, ".codex", ".claude", ".opencode", ".config"];
        if private(part) || settings.contains(&lower.as_str()) {
            return Err(format!("Paylaşım kapsamı dışında: {path}").into());
        }
    }
    Ok(path.to_lowercase())
}

pub fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn file_in(root: &Path, path: &str) -> Result<PathBuf> {
    path_key(path)?;
    // Mac'te /tmp ve /var sistemin kendi bağlantılarıdır.
    #[cfg(target_os = "macos")]
    let root = &["/tmp", "/var"]
        .iter()
        .find_map(|system| root.strip_prefix(system).ok().map(|rest| (system, rest)))
        .map_or_else(
            || root.to_path_buf(),
            |(system, rest)| Path::new("/private").join(&system[1..]).join(rest),
        );
    let mut current = PathBuf::new();
    for component in root.components() {
        current.push(component);
        if current.is_absolute() && linked(&fs::symlink_metadata(&current)?) {
            return Err("Proje kökünde bağlantı ya da junction var".into());
        }
    }
    for part in path.split('/') {
        current.push(part);
        if linked(&fs::symlink_metadata(&current)?) {
            return Err(format!("Bağlantı veya junction reddedildi: {path}").into());
        }
    }
    let resolved = current.canonicalize()?;
    if !resolved.starts_with(root.canonicalize()?) || !fs::metadata(&resolved)?.is_file() {
        return Err(format!("Proje içinde bir metin dosyası gerekli: {path}").into());
    }
    Ok(resolved)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Edit {
    pub path: String,
    /// Boşsa dosya yeni oluşturulur.
    #[serde(default)]
    pub before: String,
    #[serde(default)]
    pub after: String,
}

type Manifest = BTreeMap<PathBuf, [u8; 32]>;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub enum Verification {
    #[default]
    Untested,
    Running,
    Interrupted,
    Stale {
        report: String,
    },
    Failed {
        report: String,
    },
    Passed {
        report: String,
        baseline: Manifest,
        tested: Manifest,
    },
    /// Sahip farkı okuyup test çalıştırmadan onayladı.
    Approved {
        baseline: Manifest,
        tested: Manifest,
    },
}

impl Verification {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Untested => "Test bekliyor",
            Self::Running => "Test çalışıyor",
            Self::Interrupted => "Doğrulama kesildi",
            Self::Stale { .. } => "Yeniden doğrulama gerekli",
            Self::Failed { .. } => "Doğrulama başarısız",
            Self::Passed { .. } => "Doğrulandı",
            Self::Approved { .. } => "Test edilmeden sahip tarafından onaylandı",
        }
    }
    pub fn report(&self) -> Option<&str> {
        match self {
            Self::Failed { report } | Self::Stale { report } | Self::Passed { report, .. } => {
                Some(report)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Candidate {
    pub root: PathBuf,
    /// Paylaşım kapsamındaki dosyalar ve boyutları. İçerik gerektiğinde okunur.
    pub files: BTreeMap<String, u64>,
    pub original: BTreeMap<String, String>,
    pub revised: BTreeMap<String, String>,
    pub verification: Verification,
    /// Proje klasörüne en son yazdığımız metinler. Dosya bundan farklıysa dışarıda değişmiştir.
    pub saved: BTreeMap<String, String>,
    /// Klasöre yazılamayan dosyalar ve nedenleri.
    pub blocked: BTreeMap<String, String>,
    /// Değişiklikler beklemeden klasöre yazılır. Eski sürümden kalan oturumlarda kapalıdır.
    pub direct: bool,
}

pub const SKIPPED_FOLDERS: [&str; 14] = [
    "target",
    "node_modules",
    "dist",
    "build",
    "out",
    "vendor",
    "coverage",
    "bin",
    "obj",
    "venv",
    "__pycache__",
    "pods",
    "deriveddata",
    "bower_components",
];
pub const BINARY: [&str; 38] = [
    "png", "jpg", "jpeg", "gif", "webp", "ico", "icns", "bmp", "svgz", "pdf", "zip", "gz", "tar",
    "7z", "rar", "apk", "aab", "ipa", "jar", "exe", "dll", "so", "dylib", "bin", "wasm", "woff",
    "woff2", "ttf", "otf", "eot", "mp3", "mp4", "wav", "ogg", "mov", "sqlite", "sqlite3", "db",
];

fn collect(
    root: &Path,
    relative: &str,
    scope: &[String],
    files: &mut BTreeMap<String, u64>,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(root.join(relative))?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_lowercase();
        let metadata = fs::symlink_metadata(entry.path())?;
        if name.starts_with('.') || linked(&metadata) || path_key(&name).is_err() {
            continue;
        }
        let path = format!("{relative}{name}");
        if metadata.is_dir() {
            let folder = format!("{path}/");
            let relevant = within(&folder, scope)
                || scope
                    .iter()
                    .any(|entry| entry.to_lowercase().starts_with(&folder.to_lowercase()));
            if relevant && !SKIPPED_FOLDERS.contains(&lower.as_str()) {
                collect(root, &folder, scope, files)?;
            }
        } else if metadata.len() <= MAX_FILE
            && within(&path, scope)
            && path_key(&path).is_ok()
            && !lower.ends_with(".log")
            && !BINARY.contains(&lower.rsplit('.').next().unwrap_or(""))
        {
            files.insert(path, metadata.len());
            if files.len() > MAX_FILES {
                return Err(format!(
                    "Projede {MAX_FILES} dosyadan fazlası var. Çalışılacak klasörleri belirt"
                )
                .into());
            }
        }
    }
    Ok(())
}

impl Candidate {
    /// Kapsam boşsa bütün proje taranır. Satırlar dosya veya `klasör/` olabilir.
    pub fn scan(root: PathBuf, scope: Vec<String>) -> Result<Self> {
        if !root.is_absolute() || !root.is_dir() {
            return Err("Geliştirme için mevcut klasörü olan bir proje seç".into());
        }
        let mut wanted = Vec::new();
        for line in scope {
            let path = line.trim().replace('\\', "/");
            let path = path.trim_start_matches("./").trim_end_matches('/');
            if path.is_empty() {
                continue;
            }
            path_key(path)?;
            let real = root.join(path);
            if real.is_dir() {
                wanted.push(format!("{path}/"));
            } else {
                file_in(&root, path).map_err(|e| format!("{path} okunamadı: {e}"))?;
                wanted.push(path.to_owned());
            }
        }
        if wanted.is_empty() {
            wanted.push("/".into());
        }
        let mut files = BTreeMap::new();
        collect(&root, "", &wanted, &mut files)?;
        Ok(Self {
            root,
            files,
            ..Self::default()
        })
    }

    /// Proje klasörü değişince üretilen dosyalar kalır, liste yeni yerden okunur.
    /// Test ve onay eski yere ait olduğu için yeniden istenir.
    pub fn relocate(&mut self, root: PathBuf) {
        self.files =
            Self::scan(root.clone(), Vec::new()).map_or_else(|_| BTreeMap::new(), |c| c.files);
        self.root = root;
        self.verification = Verification::Untested;
        self.saved.clear();
        self.blocked.clear();
        self.refresh();
    }

    /// Toplantıda okunan metinler geliştirme başlarken diskten yeniden alınır.
    pub fn refresh(&mut self) {
        if self.revised.is_empty() {
            self.original.clear();
        }
    }

    /// Dosyanın güncel halini verir. İlk okumada başlangıç sürümünü kaydeder.
    pub fn load(&mut self, path: &str) -> Result<String> {
        if let Some(text) = self.context(path) {
            return Ok(text.to_owned());
        }
        if !self.files.contains_key(path) {
            return Err(format!("Paylaşım kapsamında yok: {path}").into());
        }
        let real = file_in(&self.root, path)?;
        if fs::metadata(&real)?.len() > MAX_FILE {
            return Err(format!("Dosya çok büyük: {path}").into());
        }
        let data =
            fs::read_to_string(&real).map_err(|_| format!("Metin olarak okunamadı: {path}"))?;
        if data.contains('\0') {
            return Err(format!("İkili dosya: {path}").into());
        }
        if has_credentials(&data) {
            return Err(format!("Kimlik bilgisi olabilecek içerik bulundu: {path}").into());
        }
        self.original.insert(path.to_owned(), data.clone());
        Ok(data)
    }
    /// Ajanın istediği dosyaları, klasör listelerini ve arama sonuçlarını verir.
    /// Kapsam, gizli dosya ve boyut kuralları burada da geçerlidir. Hiçbir şey yazmaz.
    pub fn answer(&mut self, files: &[String], search: &[String], limit: usize) -> String {
        let mut out = String::new();
        let add = |out: &mut String, title: String, text: &str| {
            let left = limit.saturating_sub(out.len());
            let cut = &text[..text.floor_char_boundary(left)];
            let mark = if cut.len() < text.len() {
                format!(
                    "\n[truncated after {} of {} lines. Ask for path:start-end to read another part]",
                    cut.lines().count(),
                    text.lines().count()
                )
            } else {
                String::new()
            };
            out.push_str(&format!("\n=== {title} ===\n{cut}{mark}\n"));
        };
        for wanted in files.iter().take(20) {
            let path = wanted.trim().replace('\\', "/");
            let path = path.trim_start_matches("./").trim_start_matches('/');
            let (path, lines) = line_range(path);
            let known = self
                .files
                .keys()
                .find(|file| file.eq_ignore_ascii_case(path))
                .cloned()
                .unwrap_or_else(|| path.to_owned());
            match self.load(&known) {
                Ok(text) => match lines {
                    None => add(&mut out, known, &text),
                    Some((from, to)) => {
                        let part: Vec<&str> =
                            text.lines().skip(from - 1).take(to + 1 - from).collect();
                        add(&mut out, format!("{known}:{from}-{to}"), &part.join("\n"));
                    }
                },
                Err(error) => {
                    let folder = format!("{}/", path.trim_end_matches('/'));
                    let list: Vec<&str> = self
                        .files
                        .keys()
                        .filter(|file| path.is_empty() || file.starts_with(&folder))
                        .map(String::as_str)
                        .take(400)
                        .collect();
                    if list.is_empty() {
                        add(&mut out, path.to_owned(), &error.to_string());
                    } else {
                        add(&mut out, folder, &list.join("\n"));
                    }
                }
            }
        }
        for term in search
            .iter()
            .map(|t| t.trim())
            .filter(|t| t.len() > 1)
            .take(6)
        {
            let needle = term.to_lowercase();
            let mut hits = Vec::new();
            let paths: Vec<String> = self.files.keys().cloned().collect();
            for path in paths {
                let Ok(text) = self.load(&path) else {
                    continue;
                };
                for (n, line) in text.lines().enumerate() {
                    if line.to_lowercase().contains(&needle) {
                        let line: String = line.trim().chars().take(200).collect();
                        hits.push(format!("{path}:{}: {line}", n + 1));
                    }
                }
                if hits.len() >= 60 {
                    hits.truncate(60);
                    break;
                }
            }
            if hits.is_empty() {
                hits.push("no results".into());
            }
            add(&mut out, format!("search: {term}"), &hits.join("\n"));
        }
        out
    }
    pub fn context(&self, path: &str) -> Option<&str> {
        self.revised
            .get(path)
            .or_else(|| self.original.get(path))
            .map(String::as_str)
    }
    /// Yalnızca bir görevin dosyalarını taşıyan küçük kopya. Yanıt burada denenir.
    pub fn slice(&self, task: &Task) -> Self {
        let pick = |map: &BTreeMap<String, String>| {
            map.iter()
                .filter(|(path, _)| task.write.contains(path))
                .map(|(path, text)| (path.clone(), text.clone()))
                .collect()
        };
        Self {
            root: self.root.clone(),
            files: self
                .files
                .iter()
                .filter(|(path, _)| task.write.contains(path))
                .map(|(path, size)| (path.clone(), *size))
                .collect(),
            original: pick(&self.original),
            revised: pick(&self.revised),
            ..Self::default()
        }
    }
    pub fn stage(&mut self, task: &Task, edits: Vec<Edit>) -> Result<()> {
        let mut updated = self.revised.clone();
        if edits.len() > 200 {
            return Err("The patch is too large".into());
        }
        for Edit {
            path,
            before,
            after,
        } in edits
        {
            path_key(&path)?;
            if !task.write.contains(&path) || after.contains('\0') {
                return Err(format!(
                    "{path} is not in your write list. Change only these: {}",
                    task.write.join(", ")
                )
                .into());
            }
            let current = updated.get(&path).or_else(|| self.original.get(&path));
            let new = match current {
                None if self.files.contains_key(&path) => {
                    return Err(
                        format!("{path} cannot be changed because it could not be read").into(),
                    );
                }
                None if before.is_empty() => after,
                None => {
                    return Err(format!(
                        "{path} does not exist yet. Leave before empty to create it"
                    )
                    .into());
                }
                Some(text) if text.trim().is_empty() && before.is_empty() => after,
                Some(_) if before.is_empty() => {
                    return Err(format!(
                        "{path} already exists. Put the exact current text to replace in before"
                    )
                    .into());
                }
                Some(text) => {
                    // Modeller satır sonlarını LF olarak döndürür. Windows dosyasının düzeni korunur.
                    let windows = text.contains("\r\n");
                    let fit = |part: &str| {
                        let plain = part.replace("\r\n", "\n");
                        if windows {
                            plain.replace('\n', "\r\n")
                        } else {
                            plain
                        }
                    };
                    let (before, after) = if text.contains(&before) {
                        (before, if windows { fit(&after) } else { after })
                    } else {
                        (fit(&before), fit(&after))
                    };
                    let found = text.match_indices(&before).count();
                    if found != 1 {
                        return Err(format!(
                            "The before text occurs {found} times in {path}. Pick an exact fragment of the current text that occurs once"
                        )
                        .into());
                    }
                    text.replacen(&before, &after, 1)
                }
            };
            if new.trim().is_empty() {
                return Err(format!("{path} cannot be emptied").into());
            }
            if new.len() as u64 > MAX_FILE {
                return Err(format!("{path} is too large").into());
            }
            if has_credentials(&new) && !current.is_some_and(|text| has_credentials(text)) {
                return Err(format!("A secret key cannot be written into {path}").into());
            }
            if self.original.get(&path) == Some(&new) {
                updated.remove(&path);
            } else {
                updated.insert(path, new);
            }
        }
        self.revised = updated;
        self.verification = Verification::Untested;
        Ok(())
    }

    pub fn verified(&self) -> bool {
        matches!(
            self.verification,
            Verification::Passed { .. } | Verification::Approved { .. }
        )
    }

    /// Klasöre henüz yazılmamış değişiklik var mı?
    pub fn pending(&self) -> bool {
        self.revised != self.saved
    }

    /// Değişiklikleri proje klasörüne yazar, dosyaların önceki hâlini gizli yedeğe alır.
    /// Dışarıda değişmiş dosyaya dokunmaz. `force` onu da yedekleyip üstüne yazar.
    pub fn save(&mut self, label: &str, force: bool) {
        self.direct = true;
        self.blocked.clear();
        for (path, after) in self.revised.clone() {
            if self.saved.get(&path) == Some(&after) {
                continue;
            }
            match self.write(label, &path, &after, force) {
                Ok(()) => {
                    self.saved.insert(path, after);
                }
                Err(error) => {
                    self.blocked.insert(path, error.to_string());
                }
            }
        }
        // Düzeltme turunda başlangıç hâline dönen dosyalar
        let back: Vec<String> = self
            .saved
            .keys()
            .filter(|path| !self.revised.contains_key(*path))
            .cloned()
            .collect();
        for path in back {
            let Some(original) = self.original.get(&path).cloned() else {
                continue;
            };
            match self.write(label, &path, &original, force) {
                Ok(()) => {
                    self.saved.remove(&path);
                }
                Err(error) => {
                    self.blocked.insert(path, error.to_string());
                }
            }
        }
    }
    fn write(&self, label: &str, path: &str, after: &str, force: bool) -> Result<()> {
        let ours = self.saved.get(path);
        let known = [ours, self.original.get(path)];
        let place = match on_disk(&self.root, path)? {
            Some(now) if now == after => return Ok(()),
            Some(now) => {
                if !force && !known.contains(&Some(&now)) {
                    return Err("Dosya bu sırada dışarıdan değişti".into());
                }
                if ours != Some(&now) {
                    back_up(&self.root, label, path, &now)?;
                }
                file_in(&self.root, path)?
            }
            None if !force && known.iter().any(Option::is_some) => {
                return Err("Dosya klasörden silinmiş".into());
            }
            None => new_file_in(&self.root, path, &mut Vec::new())?,
        };
        replace(&place, after)
    }

    /// Klasöre yazılanları geri alır, ekibin yazdıklarını da yedekte bırakır.
    /// Sonradan değişen dosyalara dokunmaz ve adlarını döndürür.
    pub fn undo(&mut self, label: &str) -> Vec<String> {
        let label = format!("{label}-geri-alinan");
        let mut kept = Vec::new();
        for (path, ours) in self.revised.clone() {
            let done = (|| -> Result<()> {
                if let Some(saved) = self.saved.get(&path) {
                    if on_disk(&self.root, &path)?.as_ref() != Some(saved) {
                        return Err("Dosya sonradan değişti".into());
                    }
                    back_up(&self.root, &label, &path, saved)?;
                    let old = self.original.get(&path).map(String::as_str);
                    restore(&file_in(&self.root, &path)?, old, saved)?;
                } else {
                    back_up(&self.root, &label, &path, &ours)?;
                }
                Ok(())
            })();
            if done.is_ok() {
                self.revised.remove(&path);
                self.saved.remove(&path);
                self.blocked.remove(&path);
            } else {
                kept.push(path);
            }
        }
        self.verification = Verification::Untested;
        kept
    }

    pub fn recover(&mut self) -> Option<String> {
        if matches!(self.verification, Verification::Running) {
            self.verification = Verification::Interrupted;
            return Some("Aday testi kesildi. Görevler bölümünden yeniden başlatabilirsin.".into());
        }
        None
    }

    pub fn materialize(&self) -> Result<Materialized> {
        let dir = tempfile::Builder::new().prefix("dusunme-aday-").tempdir()?;
        let baseline = scan_workspace(&self.root, Some(dir.path()))?;
        // Klasöre yazılmış olanlar kopyada zaten vardır.
        let mut waiting = self.revised.clone();
        waiting.retain(|path, after| self.saved.get(path) != Some(after));
        for (path, after) in &waiting {
            let copy = if dir.path().join(path).is_file() {
                file_in(dir.path(), path)?
            } else {
                new_file_in(dir.path(), path, &mut Vec::new())?
            };
            fs::write(copy, after)?;
        }
        let tested = overlay_manifest(&baseline, &waiting);
        Ok(Materialized {
            dir,
            baseline,
            tested,
        })
    }
}

pub struct Materialized {
    dir: tempfile::TempDir,
    baseline: Manifest,
    tested: Manifest,
}

impl Materialized {
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Kurulu JavaScript paketlerini kopyaya bağlantıyla verir, yeniden indirmek gerekmez.
    pub fn link_packages(&self, root: &Path) {
        let mut folders = vec![(PathBuf::new(), 0)];
        while let Some((folder, depth)) = folders.pop() {
            let packages = root.join(&folder).join("node_modules");
            let link = self.dir.path().join(&folder).join("node_modules");
            if packages.is_dir() && !link.exists() {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("cmd")
                        .args(["/d", "/c", "mklink", "/J"])
                        .arg(&link)
                        .arg(&packages)
                        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
                        .output();
                }
                #[cfg(unix)]
                let _ = std::os::unix::fs::symlink(&packages, &link);
            }
            if depth == 4 {
                continue;
            }
            let inside = fs::read_dir(self.dir.path().join(&folder))
                .into_iter()
                .flatten();
            for entry in inside.flatten() {
                if entry.file_name() != "node_modules"
                    && fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_dir() && !linked(&m))
                {
                    folders.push((folder.join(entry.file_name()), depth + 1));
                }
            }
        }
    }

    pub fn complete(self, passed: bool, report: String) -> Verification {
        if !passed {
            return Verification::Failed { report };
        }
        let current = scan_workspace(self.dir.path(), None);
        if let Ok(current) = current
            && self
                .tested
                .iter()
                .all(|(path, digest)| current.get(path) == Some(digest))
        {
            return Verification::Passed {
                report,
                baseline: self.baseline,
                tested: self.tested,
            };
        }
        Verification::Failed {
            report: format!(
                "{report}\nAdayın test öncesi dosyaları çalışma sırasında değişti veya yeniden okunamadı."
            ),
        }
    }
}

fn overlay_manifest(baseline: &Manifest, revised: &BTreeMap<String, String>) -> Manifest {
    let mut tested = baseline.clone();
    for (path, content) in revised {
        let path = path.split('/').collect::<PathBuf>();
        tested.insert(
            manifest_path(path),
            Sha256::digest(content.as_bytes()).into(),
        );
    }
    tested
}

fn manifest_path(path: PathBuf) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path
    }
}

/// `AD_PASSWORD=değer` veya `"API_KEY": "uzun değer"` satırları. Kodda geçen değişken adları sayılmaz.
fn secret_field(line: &str) -> bool {
    let line = line.trim().trim_end_matches(',');
    let Some((name, value)) = line.split_once(['=', ':']) else {
        return false;
    };
    let name = name
        .trim()
        .trim_start_matches("export ")
        .trim_matches(['{', '"', '\'', ' ']);
    let constant = name.len() > 3
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    let secret = [
        "PASSWORD",
        "SECRET",
        "TOKEN",
        "PRIVATE",
        "_KEY",
        "KEY_WRAP",
        "CREDENTIAL",
    ]
    .iter()
    .any(|word| name.contains(word));
    let value = value.trim().trim_matches(['"', '\'', '}', ' ']);
    // Yer tutucular ve başka değişkene atıflar gizli değildir.
    let real = value.len() >= 6
        && !value.contains([' ', '(', '$', '<', '{', '%'])
        && !["change", "example", "your", "xxx", "process.", "env."]
            .iter()
            .any(|word| value.to_lowercase().contains(word));
    let long = value.len() >= 20 && value.chars().any(|c| c.is_ascii_digit());
    constant && secret && real && (name.contains("PASSWORD") || long)
}

pub fn has_credentials(source: &str) -> bool {
    source.lines().any(|line| {
        if secret_field(line) {
            return true;
        }
        let lowered = line.to_ascii_lowercase();
        lowered.contains("private key-----")
            || [
                "sk-ant-",
                "sk-proj-",
                "ghp_",
                "github_pat_",
                "akia",
                "nvapi-",
                "glpat-",
                "xoxb-",
                "sk_live_",
                "rk_live_",
            ]
            .iter()
            .any(|marker| {
                lowered.match_indices(marker).any(|(at, _)| {
                    line[at + marker.len()..]
                        .bytes()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
                        .count()
                        >= 16
                })
            })
    })
}

/// Dosyanın klasördeki güncel metni, yoksa `None`.
fn on_disk(root: &Path, path: &str) -> Result<Option<String>> {
    if fs::symlink_metadata(root.join(path)).is_err() {
        path_key(path)?;
        return Ok(None);
    }
    Ok(Some(fs::read_to_string(file_in(root, path)?)?))
}
/// Yarım dosya bırakmadan yazar: önce yanına yazılır, sonra yerine geçer.
pub fn replace(place: &Path, text: &str) -> Result<()> {
    let folder = place.parent().ok_or("Hedef dizin bulunamadı")?;
    let mut output = tempfile::NamedTempFile::new_in(folder)?;
    output.write_all(text.as_bytes())?;
    output.as_file().sync_all()?;
    if let Ok(old) = fs::metadata(place) {
        output.as_file().set_permissions(old.permissions())?;
    }
    output.persist(place)?;
    Ok(())
}
/// Yedeklerin gizli klasörünü hazırlar.
pub fn vault(root: &Path, label: &str) -> Result<PathBuf> {
    let mut folder = root.to_path_buf();
    for part in [HIDDEN, "yedek"].into_iter().chain(label.split('/')) {
        folder.push(part);
        match fs::symlink_metadata(&folder) {
            Ok(metadata) if linked(&metadata) || !metadata.is_dir() => {
                return Err("Yedek klasörü kullanılamıyor".into());
            }
            Ok(_) => {}
            Err(_) => {
                fs::create_dir(&folder)?;
                if part == HIDDEN {
                    fs::write(folder.join(".gitignore"), "*\n")?;
                    hide(&folder);
                }
            }
        }
    }
    Ok(folder)
}
/// Dosyanın önceki metnini `.aimece/yedek/<etiket>/` altına koyar. Var olan yedeği ezmez.
pub fn back_up(root: &Path, label: &str, path: &str, text: &str) -> Result<()> {
    let folder = vault(root, label)?;
    for copy in 1..1000 {
        let name = if copy == 1 {
            path.to_owned()
        } else {
            format!("{path}.{copy}")
        };
        match on_disk(&folder, &name)? {
            Some(old) if old == text => return Ok(()),
            Some(_) => {}
            None => return replace(&new_file_in(&folder, &name, &mut Vec::new())?, text),
        }
    }
    Err("Yedek alınamadı".into())
}
#[cfg(windows)]
fn hide(folder: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW};
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    unsafe { SetFileAttributesW(name.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
}
/// Noktayla başlayan ad diğer sistemlerde zaten gizlidir.
#[cfg(not(windows))]
fn hide(_: &Path) {}

fn restore(path: &Path, old: Option<&str>, new: &str) -> Result<()> {
    if fs::read(path)? != new.as_bytes() {
        return Err(format!("Harici düzenleme korundu: {}", path.display()).into());
    }
    let Some(old) = old else {
        fs::remove_file(path)?;
        return Ok(());
    };
    let mut output =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Geri alma dizini bulunamadı")?)?;
    output.write_all(old.as_bytes())?;
    output
        .as_file()
        .set_permissions(fs::metadata(path)?.permissions())?;
    output.persist(path)?;
    Ok(())
}

/// Henüz bulunmayan bir dosyanın yolunu hazırlar. Açtığı klasörleri `created` listesine yazar.
fn new_file_in(root: &Path, path: &str, created: &mut Vec<PathBuf>) -> Result<PathBuf> {
    path_key(path)?;
    let mut current = root.canonicalize()?;
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop().ok_or("Dosya adı gerekli")?;
    for part in parts {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if linked(&metadata) || !metadata.is_dir() => {
                return Err(format!("Hedef klasör kullanılamıyor: {path}").into());
            }
            Ok(_) => {}
            Err(_) => {
                fs::create_dir(&current)?;
                created.push(current.clone());
            }
        }
    }
    current.push(name);
    if fs::symlink_metadata(&current).is_ok() {
        return Err(format!("Yeni dosyanın adı artık dolu: {path}").into());
    }
    Ok(current)
}

/// Yöneticiye ve sahibine gösterilen kısa satır farkı.
/// `yol:120-300` biçimindeki satır aralığını ayırır.
fn line_range(path: &str) -> (&str, Option<(usize, usize)>) {
    let range = path.rsplit_once(':').and_then(|(name, lines)| {
        let (from, to) = lines.split_once('-').unwrap_or((lines, lines));
        let (from, to) = (from.trim().parse().ok()?, to.trim().parse().ok()?);
        (from >= 1 && to >= from).then_some((name, (from, to)))
    });
    range.map_or((path, None), |(name, lines)| (name, Some(lines)))
}

pub fn change_text(before: &str, after: &str) -> Vec<(char, String)> {
    let old: Vec<_> = before.lines().collect();
    let new: Vec<_> = after.lines().collect();
    let common = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[common..]
        .iter()
        .rev()
        .zip(new[common..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let line = |mark: char| move |text: &&str| (mark, (*text).to_owned());
    old[common.saturating_sub(2)..common]
        .iter()
        .map(line(' '))
        .chain(old[common..old.len() - suffix].iter().map(line('-')))
        .chain(new[common..new.len() - suffix].iter().map(line('+')))
        .chain(new[new.len() - suffix..].iter().take(2).map(line(' ')))
        .collect()
}

fn scan_workspace(root: &Path, copy_to: Option<&Path>) -> Result<Manifest> {
    let mut manifest = Manifest::new();
    visit_workspace(
        root,
        Path::new(""),
        copy_to,
        &mut manifest,
        &mut (20_000, 300_000_000),
    )?;
    Ok(manifest)
}

fn visit_workspace(
    root: &Path,
    relative: &Path,
    copy_to: Option<&Path>,
    manifest: &mut Manifest,
    remaining: &mut (u32, u64),
) -> Result<()> {
    let from = root.join(relative);
    if linked(&fs::symlink_metadata(&from)?) {
        return Err("Aday klasöründe bağlantı bulundu".into());
    }
    for entry in fs::read_dir(&from)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text.starts_with('.')
            || SKIPPED_FOLDERS[..4].contains(&name_text.as_ref())
            || path_key(&name_text).is_err()
        {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path())?;
        if linked(&metadata) {
            continue;
        }
        remaining.0 = remaining
            .0
            .checked_sub(1)
            .ok_or("Aday kopyada dosya sayısı sınırı aşıldı")?;
        let source = entry.path();
        let path = relative.join(&name);
        if metadata.is_dir() {
            if let Some(to) = copy_to {
                fs::create_dir(to.join(&path))?;
            }
            visit_workspace(root, &path, copy_to, manifest, remaining)?;
        } else if metadata.is_file() {
            // Paketlenmiş uygulama ve kurulum dosyaları kaynak değildir, kopyayı yüzlerce MB büyütür.
            let ending = name_text.rsplit('.').next().unwrap_or("").to_lowercase();
            let packaged = [
                "exe", "dll", "pak", "msi", "apk", "aab", "ipa", "dmg", "iso", "zip", "7z",
            ];
            if packaged.contains(&ending.as_str()) || metadata.len() > 30_000_000 {
                continue;
            }
            let mut file = fs::File::open(source)?;
            let mut content = Vec::new();
            std::io::Read::take(&mut file, remaining.1 + 1).read_to_end(&mut content)?;
            remaining.1 = remaining
                .1
                .checked_sub(content.len() as u64)
                .ok_or("Aday kopya fazla büyük")?;
            // Anahtar taşıyan ayar dosyası kopyaya girmez, komutlar onu göremez.
            let settings = [
                "json",
                "yaml",
                "yml",
                "toml",
                "ini",
                "conf",
                "properties",
                "txt",
            ];
            if settings.contains(&ending.as_str())
                && std::str::from_utf8(&content).is_ok_and(has_credentials)
            {
                continue;
            }
            if let Some(to) = copy_to {
                let destination = to.join(&path);
                fs::write(&destination, &content)?;
                fs::set_permissions(destination, metadata.permissions())?;
            }
            if manifest
                .insert(manifest_path(path), Sha256::digest(&content).into())
                .is_some()
            {
                return Err("Aday kopyada eşdeğer dosya yolları bulundu".into());
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Agent, Status},
        providers,
    };

    fn writer() -> Task {
        Task {
            id: "T-1".into(),
            owner: Agent::new(1),
            goal: "Proje filtresi".into(),
            read: vec!["src/lib.rs".into()],
            write: vec!["src/lib.rs".into()],
            acceptance: vec!["Sadece açık proje".into()],
            decision_revision: Some(1),
            state: Status::Queued,
            ..Task::default()
        }
    }

    #[test]
    fn path_scope_rejects_escapes_and_secrets() {
        for path in [
            "../not",
            "C:/not",
            "src\\not",
            "src/NUL.rs",
            "src/abc.",
            "src/.env",
            "src/id_rsa",
            "dir/a:b",
        ] {
            assert!(path_key(path).is_err(), "{path}");
        }
        assert!(path_key("src/Türkçe dosya.rs").is_ok());
        assert_eq!(line_range("a/b.rs:12-40"), ("a/b.rs", Some((12, 40))));
        assert_eq!(line_range("a/b.rs"), ("a/b.rs", None));
        for secret in [
            "app-release.env",
            "x.jks",
            "server/a.KEY",
            ".env.local",
            "nvidia.local.json",
            "a/client_secret.json",
        ] {
            assert!(path_key(secret).is_err(), "{secret}");
        }
        assert!(has_credentials("STORE_PASSWORD=gizli-parola"));
        assert!(has_credentials(
            "  \"NVIDIA_KEY_WRAP\": \"aB3dE5fG7hJ9kL1mN3pQ5rS7tU9vW1x=\","
        ));
        assert!(has_credentials(
            r#"{"WRAP_KEY": "aB3dE5fG7hJ9kL1mN3pQ5rS7tU9vW1x="}"#
        ));
        assert!(path_key("src/secrets.ts").is_ok() && path_key("src/local.ts").is_ok());
        for plain in [
            "const API_KEY = process.env.API_KEY",
            "PASSWORD=",
            "DB_PASSWORD=${DB_PASSWORD}",
            "API_KEY=your-key-here-1234567890",
            "let token = read_token();",
        ] {
            assert!(!has_credentials(plain), "{plain}");
        }
        assert_eq!(line_range("a/b.rs:9-3").1, None);
        assert!(path_key("app/[id]/page.tsx").is_ok());
    }

    #[test]
    fn whole_project_is_indexed_without_generated_or_secret_files() -> Result<()> {
        let folder = tempfile::tempdir()?;
        for (path, text) in [
            ("web/src/a.ts", "a"),
            ("web/node_modules/x/i.js", "x"),
            ("web/.env", "S=1"),
            ("logo.png", "x"),
            ("README.md", "r"),
        ] {
            let file = folder.path().join(path);
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(file, text)?;
        }
        let all = Candidate::scan(folder.path().into(), vec![])?;
        assert_eq!(
            all.files.keys().collect::<Vec<_>>(),
            ["README.md", "web/src/a.ts"]
        );
        let mut reader = all.clone();
        let answer = reader.answer(
            &["web/src/A.ts".into(), "web/.env".into(), "web".into()],
            &["R".into(), "rR".into()],
            5_000,
        );
        assert!(answer.contains("=== web/src/a.ts ===\na"));
        assert!(!answer.contains("S=1"));
        assert!(answer.contains("search: rR") && answer.contains("no results"));
        let web = Candidate::scan(folder.path().into(), vec!["web".into()])?;
        assert_eq!(web.files.len(), 1);
        assert!(Candidate::scan(folder.path().into(), vec!["yok.txt".into()]).is_err());
        Ok(())
    }

    #[test]
    fn new_files_and_windows_line_endings_survive_apply() -> Result<()> {
        let folder = tempfile::tempdir()?;
        fs::write(folder.path().join("a.txt"), "bir\r\niki\r\nüç\r\n")?;
        let mut candidate = Candidate::scan(folder.path().into(), vec![])?;
        candidate.load("a.txt")?;
        let task = Task {
            write: vec!["a.txt".into(), "yeni/klasör/b.txt".into()],
            ..writer()
        };
        let edit = |path: &str, before: &str, after: &str| Edit {
            path: path.into(),
            before: before.into(),
            after: after.into(),
        };
        assert!(
            candidate
                .stage(&task, vec![edit("a.txt", "", "hepsi")])
                .is_err()
        );
        assert!(
            candidate
                .stage(&task, vec![edit("a.txt", "yok", "x")])
                .is_err()
        );
        candidate.stage(
            &task,
            vec![
                edit("a.txt", "bir\niki\n", "bir\n"),
                edit("yeni/klasör/b.txt", "", "merhaba\n"),
            ],
        )?;
        assert_eq!(candidate.context("a.txt"), Some("bir\r\nüç\r\n"));
        candidate.save("oturum-1", false);
        assert!(candidate.blocked.is_empty() && !candidate.pending());
        assert_eq!(
            fs::read_to_string(folder.path().join("yeni/klasör/b.txt"))?,
            "merhaba\n"
        );
        assert_eq!(
            fs::read_to_string(folder.path().join("a.txt"))?,
            "bir\r\nüç\r\n"
        );
        let hidden = folder.path().join(HIDDEN);
        assert_eq!(
            fs::read_to_string(hidden.join("yedek/oturum-1/a.txt"))?,
            "bir\r\niki\r\nüç\r\n"
        );
        assert_eq!(fs::read_to_string(hidden.join(".gitignore"))?, "*\n");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            assert_ne!(fs::metadata(&hidden)?.file_attributes() & 2, 0);
        }
        let again = Candidate::scan(folder.path().into(), vec![])?;
        assert_eq!(again.files.len(), 2, "yedek ajanlara görünmez");
        assert!(path_key(".aimece/yedek/a.txt").is_err());
        Ok(())
    }

    #[test]
    fn outside_edits_are_never_lost_and_undo_restores_the_start() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("a.txt");
        fs::write(&file, "ilk")?;
        let mut work = Candidate::scan(folder.path().into(), vec![])?;
        work.load("a.txt")?;
        let read = |path: &str| fs::read_to_string(folder.path().join(path));
        for text in ["taslak", "düzeltme"] {
            work.revised.insert("a.txt".into(), text.into());
            work.save("oturum-1", false);
            assert_eq!(read("a.txt")?, text);
        }
        work.revised.insert("yeni.txt".into(), "y".into());
        work.save("oturum-1", false);
        let kept = folder.path().join(".aimece/yedek/oturum-1");
        assert_eq!(fs::read_dir(&kept)?.count(), 1, "ara taslak yedeklenmez");

        fs::write(&file, "elle")?;
        work.revised.insert("a.txt".into(), "son".into());
        work.save("oturum-1", false);
        assert!(work.blocked.contains_key("a.txt"));
        assert_eq!(read("a.txt")?, "elle");
        work.save("oturum-1", true);
        assert!(work.blocked.is_empty(), "{:?}", work.blocked);
        assert_eq!(read("a.txt")?, "son");
        assert_eq!(read(".aimece/yedek/oturum-1/a.txt")?, "ilk");
        assert_eq!(read(".aimece/yedek/oturum-1/a.txt.2")?, "elle");

        // Yarıda kesilen yazma: dosya yazılmış ama kayda geçmemiş olabilir.
        work.saved.clear();
        work.save("oturum-1", false);
        assert!(work.blocked.is_empty() && !work.pending());

        fs::write(folder.path().join("yeni.txt"), "elle")?;
        assert_eq!(work.undo("oturum-1"), ["yeni.txt"]);
        assert_eq!(read("a.txt")?, "ilk");
        assert_eq!(read("yeni.txt")?, "elle");
        assert_eq!(read(".aimece/yedek/oturum-1-geri-alinan/a.txt")?, "son");
        Ok(())
    }

    #[tokio::test]
    async fn fixture_fails_then_candidate_passes_and_saving_detects_external_edit() -> Result<()> {
        let folder = tempfile::Builder::new().prefix("AImece ").tempdir()?;
        fs::create_dir(folder.path().join("src"))?;
        let original = include_str!("../tests/fixtures/arama/src/lib.rs");
        let target = folder.path().join("src/lib.rs");
        fs::write(
            folder.path().join("Cargo.toml"),
            include_str!("../tests/fixtures/arama/Cargo.toml"),
        )?;
        fs::write(&target, original)?;
        let unrelated = folder.path().join("ayar.txt");
        fs::write(&unrelated, "başlangıç")?;
        let (_stop, cancel) = tokio::sync::watch::channel(false);
        let (failed, report) = providers::cargo_test(folder.path(), cancel.clone()).await?;
        assert!(!failed, "{report}");
        assert!(
            report.contains("search_stays_in_current_project"),
            "{report}"
        );
        let mut candidate = Candidate::scan(folder.path().into(), vec!["src/lib.rs".into()])?;
        candidate.load("src/lib.rs")?;
        let valid = Edit {
            path: "src/lib.rs".into(),
            before: "note.title == title".into(),
            after: "note.project_id == project_id && note.title == title".into(),
        };
        let invalid = Edit {
            path: "Cargo.toml".into(),
            before: "2024".into(),
            after: "2021".into(),
        };
        assert!(
            candidate
                .stage(&writer(), vec![valid.clone(), invalid])
                .is_err()
        );
        assert!(candidate.revised.is_empty());
        candidate.stage(&writer(), vec![valid])?;
        assert_eq!(fs::read_to_string(&target)?, original);
        let isolated = candidate.materialize()?;
        let (passed, report) = providers::cargo_test(isolated.path(), cancel).await?;
        assert!(passed, "{report}");
        candidate.verification = isolated.complete(passed, report);
        assert!(candidate.verified());
        fs::write(&target, "Harici kullanıcı değişikliği")?;
        candidate.save("oturum-1", false);
        assert!(candidate.blocked.contains_key("src/lib.rs"));
        assert_eq!(fs::read_to_string(&target)?, "Harici kullanıcı değişikliği");
        fs::write(&target, original)?;
        candidate.save("oturum-1", false);
        assert!(fs::read_to_string(&target)?.contains("note.project_id == project_id"));
        Ok(())
    }
}
