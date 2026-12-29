//! Sohbetteki ajanın bilgisayardaki elleri: her türlü dosyayı okur, görsellere bakar, yazar, taşır ve siler.
//! Gizli anahtar dosyaları burada da kapalıdır. Değişen her dosyanın eski hâli yedeğe alınır.
use crate::{
    memory::Result,
    workspace::{BINARY, HIDDEN, SKIPPED_FOLDERS, has_credentials, private, replace, vault},
};
use base64::Engine;
use std::{
    fs,
    io::Cursor,
    path::{Component, Path, PathBuf},
};

/// Mesaja eklenen dosyalar ajana bu önekle görünür, diskteki yer modele gitmez.
pub const ATTACHED: &str = "ek:";
const LARGEST: u64 = 50_000_000;
const PICTURES: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff",
];

/// Modele giden görsel.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub kind: &'static str,
    /// Base64
    pub data: String,
}
/// Aracın sonucu: metin ve varsa görseller.
#[derive(Clone, Debug, Default)]
pub struct Told {
    pub text: String,
    pub pictures: Vec<Picture>,
}
impl From<String> for Told {
    fn from(text: String) -> Self {
        Self {
            text,
            pictures: Vec::new(),
        }
    }
}

/// Ajanın çalıştığı yer.
#[derive(Clone, Debug, Default)]
pub struct Desk {
    /// Açık projenin klasörü. Projesiz sohbette kullanıcı klasörüdür.
    pub root: PathBuf,
    pub project: bool,
    /// Mesajlara eklenen dosyaların klasörü.
    pub attached: PathBuf,
    /// Proje dışındaki dosyaların eski hâlinin yedeklendiği klasör.
    pub vault: PathBuf,
    /// Yedekteki alt klasör.
    pub label: String,
    /// Açık eklentilerin klasörleri. İzin istemeden okunur, değiştirilemez.
    pub open: Vec<PathBuf>,
}
/// Çözümlenmiş yol.
#[derive(Clone, Debug)]
pub struct Place {
    pub real: PathBuf,
    /// Projedeyse göreli, değilse tam yol. Hep `/` ile ayrılır.
    pub shown: String,
    pub inside: bool,
}
impl Place {
    /// Proje dışında izin klasör başına sorulur.
    pub fn folder(&self) -> String {
        let folder = if self.real.is_dir() {
            Some(self.real.as_path())
        } else {
            self.real.parent()
        };
        slashes(folder.unwrap_or(&self.real))
    }
    fn is(&self, endings: &[&str]) -> bool {
        let name = self
            .real
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase());
        name.is_some_and(|name| endings.contains(&name.as_str()))
    }
    pub fn is_picture(&self) -> bool {
        self.is(&PICTURES)
    }
}

fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.strip_prefix("//?/").unwrap_or(&text).to_owned()
}
/// `.` ve `..` parçalarını dosyaya bakmadan çözer.
fn tidy(path: &Path) -> PathBuf {
    let mut done = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                done.pop();
            }
            part => done.push(part),
        }
    }
    done
}
/// Bağlantılar çözülmüş gerçek yol. Henüz olmayan dosyada var olan en yakın klasör çözülür.
fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = at.canonicalize() {
            return rest.iter().rev().fold(real, |all, part| all.join(part));
        }
        let (Some(name), Some(parent)) = (at.file_name(), at.parent()) else {
            return path.to_path_buf();
        };
        rest.push(name.to_owned());
        at = parent;
    }
}

impl Desk {
    pub fn place(&self, wanted: &str) -> Result<Place> {
        let wanted = wanted.trim();
        if let Some(name) = wanted.strip_prefix(ATTACHED) {
            let name = name.trim();
            if name.is_empty() || name.contains(['/', '\\', ':']) || name == ".." {
                return Err(format!("There is no attached file {wanted}").into());
            }
            return Ok(Place {
                real: self.attached.join(name),
                shown: format!("{ATTACHED}{name}"),
                inside: true,
            });
        }
        let home = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
        let path = match wanted.strip_prefix("~/").or(wanted.strip_prefix("~\\")) {
            Some(rest) => PathBuf::from(home().ok_or("The home folder is unknown")?).join(rest),
            None => PathBuf::from(wanted),
        };
        let path = if path.is_absolute() {
            // Bazı modeller proje köküne göre yolu da bölü çizgisiyle başlatır.
            let near = self.root.join(wanted.trim_start_matches('/'));
            if wanted.starts_with('/') && !path.exists() && self.project {
                near
            } else {
                path
            }
        } else {
            self.root.join(wanted.trim_start_matches(['/', '\\']))
        };
        let path = tidy(&path);
        let (real, root) = (resolved(&path), resolved(&self.root));
        let within = real.strip_prefix(&root).ok().filter(|_| self.project);
        let shown = match within {
            Some(rest) if rest.as_os_str().is_empty() => ".".to_owned(),
            Some(rest) => slashes(rest),
            None => slashes(&real),
        };
        // Yazılan ad da bağlantının gittiği yer de gizli olmamalı.
        let hidden = |path: &Path| {
            path.components().any(|part| match part {
                Component::Normal(name) => private(&name.to_string_lossy()),
                _ => false,
            })
        };
        let own = path.strip_prefix(&self.root).unwrap_or(&path);
        if hidden(own) || hidden(within.unwrap_or(&real)) {
            return Err(format!("{shown} may hold secrets, so it stays closed").into());
        }
        if within.is_some_and(|rest| rest.starts_with(HIDDEN)) {
            return Err(format!("{shown} belongs to the backups of the app").into());
        }
        let inside = within.is_some();
        Ok(Place {
            real,
            shown,
            inside,
        })
    }

    /// Dosya açık bir eklentinin içinde mi?
    pub fn is_open(&self, place: &Place) -> bool {
        self.open
            .iter()
            .any(|folder| place.real.starts_with(resolved(folder)))
    }

    /// Dosyanın eski hâlini saklar. Var olan yedeği ezmez.
    fn keep(&self, place: &Place, data: &[u8]) -> Result<()> {
        let (base, name) = if place.inside {
            (&self.root, place.shown.clone())
        } else {
            (&self.vault, place.shown.replace(':', ""))
        };
        let folder = vault(base, &self.label)?;
        let name = name.trim_start_matches('/');
        for copy in 1..1000 {
            let target = if copy == 1 {
                folder.join(name)
            } else {
                folder.join(format!("{name}.{copy}"))
            };
            if !target.exists() {
                fs::create_dir_all(target.parent().ok_or("The backup has no folder")?)?;
                return Ok(fs::write(target, data)?);
            }
            if fs::read(&target).is_ok_and(|old| old == data) {
                return Ok(());
            }
        }
        Err("The old version could not be backed up".into())
    }

    /// Metin, görsel, PDF veya klasör listesi.
    pub fn read(&self, wanted: &str, lines: Option<(usize, usize)>) -> Result<Told> {
        let place = self.place(wanted)?;
        let about = fs::metadata(&place.real)
            .map_err(|_| format!("{} does not exist. Use list_files", place.shown))?;
        if about.is_dir() {
            return self.list(wanted, "", false).map(Told::from);
        }
        if about.len() > LARGEST {
            return Err(format!(
                "{} is {} MB, too large to read at once",
                place.shown,
                about.len() / 1_000_000
            )
            .into());
        }
        if place.is_picture() {
            return look(&fs::read(&place.real)?, &place.shown);
        }
        let text = if place.is(&["pdf"]) {
            pdf(&place.real)?
        } else {
            decode(fs::read(&place.real)?).ok_or_else(|| {
                format!(
                    "{} is a binary file of {} bytes and has no text. Use run_command with a program that knows this format",
                    place.shown,
                    about.len()
                )
            })?
        };
        if has_credentials(&text) {
            return Err(
                format!("{} seems to hold a secret, so it stays closed", place.shown).into(),
            );
        }
        Ok(shown(&place.shown, &text, lines).into())
    }

    /// Klasördeki dosyalar. `all` derleme çıktıları ve bağımlılıkları da gösterir.
    pub fn list(&self, folder: &str, pattern: &str, all: bool) -> Result<String> {
        let place = self.place(folder)?;
        let mut names = Vec::new();
        let more = walk(&place, all, &mut |name, _, size| {
            if matches(pattern, name) {
                names.push(if all {
                    format!("{name}  {size}")
                } else {
                    name.to_owned()
                });
            }
            names.len() < 5_000
        })?;
        if names.is_empty() {
            return Ok("No files here".into());
        }
        names.sort();
        let mut text = clip(&names.join("\n"), 40_000);
        if more {
            text.push_str("\n[there are more files, narrow it with folder or pattern]");
        }
        Ok(text)
    }

    /// Dosya içeriklerinde arama. Sonuç `yol:satır: metin` biçimindedir.
    pub fn search(
        &self,
        text: &str,
        folder: &str,
        pattern: &str,
        regex: bool,
        all: bool,
    ) -> Result<String> {
        if text.trim().is_empty() {
            return Err("text is empty".into());
        }
        let place = self.place(folder)?;
        let wanted = if regex {
            text.to_owned()
        } else {
            regex::escape(text)
        };
        let wanted = regex::RegexBuilder::new(&wanted)
            .case_insensitive(true)
            .size_limit(2_000_000)
            .build()
            .map_err(|error| format!("This is not a valid regular expression: {error}"))?;
        let mut hits = Vec::new();
        walk(&place, all, &mut |name, real, size| {
            let ending = name.rsplit('.').next().unwrap_or("").to_lowercase();
            if size > 3_000_000 || BINARY.contains(&ending.as_str()) || !matches(pattern, name) {
                return true;
            }
            let Some(text) = fs::read(real).ok().and_then(decode) else {
                return true;
            };
            let found: Vec<_> = text
                .lines()
                .enumerate()
                .filter(|(_, line)| wanted.is_match(line))
                .take(40)
                .collect();
            if !found.is_empty() && !has_credentials(&text) {
                hits.extend(found.into_iter().map(|(n, line)| {
                    let line: String = line.trim().chars().take(240).collect();
                    format!("{name}:{}: {line}", n + 1)
                }));
            }
            hits.len() < 200
        })?;
        if hits.is_empty() {
            return Ok("No results".into());
        }
        let more = hits.len() >= 200;
        hits.truncate(200);
        let mut text = clip(&hits.join("\n"), 40_000);
        if more {
            text.push_str("\n[there are more results, narrow the search]");
        }
        Ok(text)
    }

    /// Dosyanın tamamını veya bir parçasını yazar. Önceki ve sonraki metni döndürür.
    pub fn write(
        &self,
        wanted: &str,
        old: Option<&str>,
        new: &str,
        every: bool,
    ) -> Result<(Place, Option<String>, String)> {
        let place = self.place(wanted)?;
        if place.shown.starts_with(ATTACHED) {
            return Err("Attached files cannot be changed. Write a copy into the project".into());
        }
        if place.real.is_dir() {
            return Err(format!("{} is a folder", place.shown).into());
        }
        let data = fs::read(&place.real).ok();
        let before = match (&data, old) {
            (None, Some(_)) => {
                return Err(format!("{} does not exist. Use write_file", place.shown).into());
            }
            (None, None) => None,
            (Some(data), _) => Some(String::from_utf8(data.clone()).map_err(|_| {
                format!(
                    "{} is not a UTF-8 text file, change it with run_command",
                    place.shown
                )
            })?),
        };
        let after = match (&before, old) {
            (Some(text), Some(old)) => {
                swap(text, old, new, every).map_err(|error| format!("{}: {error}", place.shown))?
            }
            _ => new.to_owned(),
        };
        if before.as_deref() == Some(&after) {
            return Err("The file already has this content".into());
        }
        if has_credentials(&after) && !before.as_deref().is_some_and(has_credentials) {
            return Err(format!("A secret key cannot be written into {}", place.shown).into());
        }
        if let Some(data) = &data {
            self.keep(&place, data)?;
        }
        fs::create_dir_all(place.real.parent().ok_or("The file has no folder")?)?;
        replace(&place.real, &after)?;
        Ok((place, before, after))
    }

    /// Dosyayı yedekleyip siler. Metin dosyasının içeriğini geri alma için döndürür.
    pub fn remove(&self, wanted: &str) -> Result<(Place, Option<String>)> {
        let place = self.movable(wanted)?;
        let data = fs::read(&place.real)?;
        self.keep(&place, &data)?;
        fs::remove_file(&place.real)?;
        Ok((place, String::from_utf8(data).ok()))
    }

    /// Dosyayı veya klasörü taşır ya da adını değiştirir. Dolu hedefin üstüne yazmaz.
    pub fn shift(&self, from: &str, to: &str) -> Result<(Place, Place, Option<String>)> {
        let from = self.place(from)?;
        if from.shown.starts_with(ATTACHED) || !from.real.is_dir() {
            self.movable(&from.shown)?;
        }
        if from.shown == "." {
            return Err("The project folder itself cannot be moved".into());
        }
        let to = self.place(to)?;
        if to.shown.starts_with(ATTACHED) {
            return Err("Nothing can be moved into the attached files".into());
        }
        // Yalnızca harf büyüklüğü değişen ad aynı dosyayı gösterir.
        let same = from.shown.eq_ignore_ascii_case(&to.shown);
        if to.real.exists() && !same {
            return Err(format!("{} already exists", to.shown).into());
        }
        let text = fs::read_to_string(&from.real).ok();
        fs::create_dir_all(to.real.parent().ok_or("The target has no folder")?)?;
        if let Err(error) = fs::rename(&from.real, &to.real) {
            // Başka sürücüye taşıma kopyalayıp silerek yapılır.
            if from.real.is_dir() {
                return Err(error.into());
            }
            fs::copy(&from.real, &to.real)?;
            fs::remove_file(&from.real)?;
        }
        Ok((from, to, text))
    }
    fn movable(&self, wanted: &str) -> Result<Place> {
        let place = self.place(wanted)?;
        if place.shown.starts_with(ATTACHED) {
            return Err("Attached files cannot be changed".into());
        }
        if place.real.is_dir() {
            return Err(format!("{} is a folder. Use run_command for folders", place.shown).into());
        }
        if !place.real.is_file() {
            return Err(format!("{} does not exist", place.shown).into());
        }
        Ok(place)
    }
}

/// Tek yerde geçen metni değiştirir. Windows satır sonları korunur.
fn swap(text: &str, old: &str, new: &str, every: bool) -> Result<String> {
    if old.is_empty() {
        return Err("old is empty. Put the exact text to replace".into());
    }
    let fit = |part: &str| part.replace("\r\n", "\n").replace('\n', "\r\n");
    let (old, new) = if text.contains("\r\n") {
        let near = if text.contains(old) {
            old.to_owned()
        } else {
            fit(old)
        };
        (near, fit(new))
    } else if text.contains(old) {
        (old.to_owned(), new.to_owned())
    } else {
        (old.replace("\r\n", "\n"), new.replace("\r\n", "\n"))
    };
    match text.matches(&old).count() {
        0 => Err("The old text was not found. Read the file again and copy it exactly".into()),
        1 => Ok(text.replacen(&old, &new, 1)),
        _ if every => Ok(text.replace(&old, &new)),
        n => Err(format!(
            "The old text occurs {n} times. Take a longer fragment that occurs once, or set replace_all"
        )
        .into()),
    }
}

fn clip(text: &str, limit: usize) -> String {
    text[..text.floor_char_boundary(limit)].to_owned()
}
fn shown(name: &str, text: &str, lines: Option<(usize, usize)>) -> String {
    const LIMIT: usize = 60_000;
    let total = text.lines().count();
    let (name, part) = match lines {
        None => (name.to_owned(), text.to_owned()),
        Some((from, to)) => {
            let part: Vec<&str> = text
                .lines()
                .skip(from.saturating_sub(1))
                .take((to + 1).saturating_sub(from))
                .collect();
            (format!("{name}:{from}-{to}"), part.join("\n"))
        }
    };
    let cut = clip(&part, LIMIT);
    let mark = if cut.len() < part.len() {
        let read = cut.lines().count();
        format!("\n[cut after {read} lines, the file has {total}. Use start and end for the rest]")
    } else {
        String::new()
    };
    format!("=== {name} ===\n{cut}{mark}")
}
/// UTF-8, UTF-16 ve eski Türkçe Windows metinleri. İkili dosyada `None` döner.
fn decode(data: Vec<u8>) -> Option<String> {
    let wide = |little: bool| {
        let units = data[2..].as_chunks::<2>().0.iter().map(|pair| {
            if little {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        });
        Some(String::from_utf16_lossy(&units.collect::<Vec<_>>()))
    };
    if data.starts_with(&[0xff, 0xfe]) {
        return wide(true);
    }
    if data.starts_with(&[0xfe, 0xff]) {
        return wide(false);
    }
    if data.contains(&0) {
        return None;
    }
    let data = match String::from_utf8(data) {
        Ok(text) => return Some(text),
        Err(error) => error.into_bytes(),
    };
    let odd = data
        .iter()
        .filter(|byte| **byte < 32 && !matches!(byte, b'\n' | b'\r' | b'\t'))
        .count();
    if odd * 50 > data.len() {
        return None;
    }
    let letter = |byte: u8| match byte {
        0xd0 => 'Ğ',
        0xdd => 'İ',
        0xde => 'Ş',
        0xf0 => 'ğ',
        0xfd => 'ı',
        0xfe => 'ş',
        other => char::from(other),
    };
    Some(data.into_iter().map(letter).collect())
}
fn pdf(path: &Path) -> Result<String> {
    // Bozuk belgede kütüphane panikleyebiliyor, uygulama bundan etkilenmez.
    let path = path.to_path_buf();
    let read = std::thread::Builder::new()
        .name("pdf".into())
        .stack_size(16 << 20)
        .spawn(move || pdf_extract::extract_text(&path).map_err(|error| error.to_string()))?
        .join();
    match read {
        Ok(Ok(text)) if !text.trim().is_empty() => Ok(text),
        Ok(Ok(_)) => Err("This PDF has no text layer, its pages are images. Turn the pages into images with run_command and read those".into()),
        Ok(Err(error)) => Err(format!("The PDF could not be read: {error}").into()),
        Err(_) => Err("The PDF could not be read".into()),
    }
}
/// Görseli modellerin kabul ettiği boyuta getirir.
pub fn look(data: &[u8], name: &str) -> Result<Told> {
    const SIDE: u32 = 1_568;
    let reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let picture = reader
        .decode()
        .map_err(|error| format!("{name} could not be opened as an image: {error}"))?;
    let (width, height) = (picture.width(), picture.height());
    let small = if width.max(height) > SIDE {
        picture.resize(SIDE, SIDE, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let mut out = Vec::new();
    small.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)?;
    let mut kind = "image/png";
    // Fotoğraflar PNG olarak çok yer tutar.
    if out.len() > 1_500_000 {
        out.clear();
        let mut flat =
            image::RgbImage::from_pixel(small.width(), small.height(), image::Rgb([255, 255, 255]));
        for (x, y, pixel) in small.to_rgba8().enumerate_pixels() {
            let alpha = u32::from(pixel[3]);
            for at in 0..3 {
                let mixed = u32::from(pixel[at]) * alpha + 255 * (255 - alpha);
                flat.get_pixel_mut(x, y)[at] = (mixed / 255) as u8;
            }
        }
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&flat)?;
        kind = "image/jpeg";
    }
    let size = if (small.width(), small.height()) == (width, height) {
        String::new()
    } else {
        format!(", shown at {}x{}", small.width(), small.height())
    };
    Ok(Told {
        text: format!("Image {name}, {width}x{height} pixels{size}"),
        pictures: vec![Picture {
            kind,
            data: base64::engine::general_purpose::STANDARD.encode(out),
        }],
    })
}

/// Klasörü gezer. `seen` yanlış döndürünce durur, o zaman sonuç doğrudur.
fn walk(place: &Place, all: bool, seen: &mut dyn FnMut(&str, &Path, u64) -> bool) -> Result<bool> {
    if place.real.is_file() {
        let size = fs::metadata(&place.real)?.len();
        seen(&place.shown, &place.real, size);
        return Ok(false);
    }
    if !place.real.is_dir() {
        return Err(format!("There is no folder {}", place.shown).into());
    }
    let start = if place.shown == "." {
        String::new()
    } else {
        format!("{}/", place.shown.trim_end_matches('/'))
    };
    let mut folders = std::collections::VecDeque::from([(place.real.clone(), start)]);
    let mut left = 200_000;
    while let Some((folder, prefix)) = folders.pop_front() {
        // Açılamayan klasör ötekileri engellemez.
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            left -= 1;
            if left == 0 {
                return Ok(true);
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(about) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if private(&name) || name == HIDDEN || crate::workspace::linked(&about) {
                continue;
            }
            let shown = format!("{prefix}{name}");
            if about.is_dir() {
                let lower = name.to_lowercase();
                if all || lower != ".git" && !SKIPPED_FOLDERS.contains(&lower.as_str()) {
                    folders.push_back((entry.path(), format!("{shown}/")));
                }
            } else if !seen(&shown, &entry.path(), about.len()) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
/// `*.rs`, `src/**/*.ts` gibi kalıplar. Bölü çizgisi yoksa yalnızca dosya adına bakılır.
fn matches(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim().trim_start_matches("./").to_lowercase();
    if pattern.is_empty() {
        return true;
    }
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let target = if pattern.contains('/') {
        path.as_str()
    } else {
        name
    };
    if !pattern.contains(['*', '?']) {
        return target.contains(&pattern);
    }
    let mut rule = String::from("^");
    let mut rest = pattern.as_str();
    while let Some(c) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**/") {
            rule.push_str("(.*/)?");
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("**") {
            rule.push_str(".*");
            rest = after;
            continue;
        }
        match c {
            '*' => rule.push_str("[^/]*"),
            '?' => rule.push_str("[^/]"),
            c => rule.push_str(&regex::escape(&c.to_string())),
        }
        rest = &rest[c.len_utf8()..];
    }
    rule.push('$');
    regex::Regex::new(&rule).is_ok_and(|rule| rule.is_match(target))
}

/// Mesaja eklenen dosyayı uygulamanın klasörüne kopyalar ve adını döndürür.
pub fn attach(folder: &Path, name: &str, data: &[u8]) -> Result<String> {
    if data.len() as u64 > LARGEST {
        return Err(format!("{name} 50 MB'den büyük").into());
    }
    if private(name) {
        return Err(format!("{name} gizli anahtar dosyası olabilir, eklenmedi").into());
    }
    fs::create_dir_all(folder)?;
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " ._-()".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim_matches([' ', '.']);
    let start = clean.char_indices().rev().nth(79).map_or(0, |(at, _)| at);
    let name = format!("{}-{}", crate::memory::now(), &clean[start..]);
    let mut name = name;
    while folder.join(&name).exists() {
        name.insert(0, '_');
    }
    fs::write(folder.join(&name), data)?;
    Ok(name)
}
pub fn attachments() -> Result<PathBuf> {
    Ok(crate::memory::data_folder()?.join("ekler"))
}
/// Ekranda görünen ad, öndeki zaman damgası olmadan.
pub fn plain_name(name: &str) -> &str {
    name.trim_start_matches('_')
        .split_once('-')
        .filter(|(stamp, _)| stamp.chars().all(|c| c.is_ascii_digit()))
        .map_or(name, |(_, name)| name)
}
pub fn is_picture(name: &str) -> bool {
    let ending = name.rsplit('.').next().unwrap_or("").to_lowercase();
    PICTURES.contains(&ending.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> Result<(tempfile::TempDir, Desk)> {
        let folder = tempfile::tempdir()?;
        let base = folder.path().canonicalize()?;
        for name in [
            "proje/.github",
            "proje/node_modules",
            "disari",
            "ekler",
            "veri",
        ] {
            fs::create_dir_all(base.join(name))?;
        }
        let desk = Desk {
            root: base.join("proje"),
            project: true,
            attached: base.join("ekler"),
            vault: base.join("veri"),
            label: "sohbet-1/1".into(),
            open: Vec::new(),
        };
        Ok((folder, desk))
    }
    fn picture(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(width, height, image::Rgb([200, 30, 30]))
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn every_file_can_be_read_except_secrets() -> Result<()> {
        let (_folder, desk) = desk()?;
        let put = |name: &str, data: &[u8]| fs::write(desk.root.join(name), data);
        put(".github/is.yml", b"on: push")?;
        put("node_modules/x.js", b"let gizli_isim = 1")?;
        put("kayit.log", b"satir")?;
        put("eski.txt", &[b'a', 0xfe, b'k'])?;
        put("genis.txt", &[0xff, 0xfe, b'n', 0, b'e', 0])?;
        put("veri.bin", &[1, 0, 2])?;
        put(".env", b"A=1")?;
        put("anahtar.txt", b"DB_PASSWORD=cok-gizli-parola")?;
        fs::write(desk.root.join("../disari/not.txt"), "dis")?;
        let read = |name: &str| desk.read(name, None).map(|told| told.text);
        assert!(read(".github/is.yml")?.contains("on: push"));
        assert!(read("node_modules/x.js")?.contains("gizli_isim"));
        assert!(read("/kayit.log")?.contains("satir"));
        assert!(read("eski.txt")?.contains("aşk"));
        assert!(read("genis.txt")?.contains("ne"));
        assert!(read("veri.bin").is_err() && read("yok.txt").is_err());
        assert!(read(".env").is_err() && read("anahtar.txt").is_err());
        assert!(read(".aimece/yedek/a").is_err());
        let outside = desk.place("../disari/not.txt")?;
        assert!(!outside.inside && outside.folder().ends_with("/disari"));
        assert!(read(&outside.shown)?.contains("dis"));

        let list = desk.list("", "", false)?;
        assert!(list.contains(".github/is.yml") && !list.contains("node_modules"));
        assert!(!list.contains(".env"));
        assert!(desk.list("", "", true)?.contains("node_modules/x.js"));
        assert_eq!(desk.list("", "**/*.yml", false)?, ".github/is.yml");
        assert_eq!(desk.list("", "*.log", false)?, "kayit.log");
        assert!(
            desk.search("ON: P", "", "", false, false)?
                .starts_with(".github/is.yml:1:")
        );
        assert!(
            desk.search(r"sat\w+", "", "*.log", true, false)?
                .contains("kayit.log")
        );
        assert_eq!(desk.search("parola", "", "", false, false)?, "No results");
        assert!(desk.search("(", "", "", true, false).is_err());
        Ok(())
    }

    #[test]
    fn pictures_reach_the_model_in_a_size_it_accepts() -> Result<()> {
        let (_folder, desk) = desk()?;
        fs::write(desk.root.join("ekran.png"), picture(3_000, 1_000))?;
        let told = desk.read("ekran.png", None)?;
        assert!(told.text.contains("3000x1000") && told.text.contains("1568x523"));
        let data = base64::engine::general_purpose::STANDARD.decode(&told.pictures[0].data)?;
        assert_eq!(image::load_from_memory(&data)?.width(), 1_568);
        let name = attach(&desk.attached, "ekran: 1.png", &picture(4, 4))?;
        assert_eq!(plain_name(&name), "ekran_ 1.png");
        assert_eq!(desk.read(&format!("ek:{name}"), None)?.pictures.len(), 1);
        assert!(desk.read("ek:../veri", None).is_err());
        assert!(attach(&desk.attached, "sunucu.pem", b"x").is_err());
        fs::write(desk.root.join("bozuk.png"), "metin")?;
        assert!(desk.read("bozuk.png", None).is_err());
        Ok(())
    }

    #[test]
    fn text_of_a_pdf_is_read_and_broken_ones_only_fail() -> Result<()> {
        let (_folder, desk) = desk()?;
        let text = "BT /F1 24 Tf 72 700 Td (Rapor 7319) Tj ET";
        let parts = [
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".to_owned(),
            format!("<</Length {}>>stream\n{text}\nendstream", text.len()),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_owned(),
        ];
        let mut file = String::from("%PDF-1.4\n");
        let mut table = String::from("0000000000 65535 f \n");
        for (n, part) in parts.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", file.len()));
            file.push_str(&format!("{} 0 obj\n{part}\nendobj\n", n + 1));
        }
        let start = file.len();
        file.push_str(&format!(
            "xref\n0 6\n{table}trailer<</Size 6/Root 1 0 R>>\nstartxref\n{start}\n%%EOF"
        ));
        fs::write(desk.root.join("a.pdf"), file)?;
        assert!(desk.read("a.pdf", None)?.text.contains("Rapor 7319"));
        fs::write(desk.root.join("b.pdf"), "%PDF-1.4 bozuk")?;
        assert!(desk.read("b.pdf", None).is_err());
        Ok(())
    }

    #[test]
    fn changes_are_backed_up_and_never_overwrite_other_files() -> Result<()> {
        let (_folder, desk) = desk()?;
        let at = |name: &str| desk.root.join(name);
        fs::write(at("a.txt"), "bir\r\niki\r\niki\r\n")?;
        assert!(desk.write("a.txt", Some("iki"), "üç", false).is_err());
        desk.write("a.txt", Some("bir\niki"), "bir\nüç", false)?;
        assert_eq!(fs::read_to_string(at("a.txt"))?, "bir\r\nüç\r\niki\r\n");
        let kept = at(".aimece/yedek/sohbet-1/1/a.txt");
        assert_eq!(fs::read_to_string(&kept)?, "bir\r\niki\r\niki\r\n");
        desk.write("yeni/b.txt", None, "b", false)?;
        assert!(desk.write("x.env", None, "b", false).is_err());
        assert!(desk.shift("yeni/b.txt", "a.txt").is_err());
        desk.shift("yeni/b.txt", "c/d.txt")?;
        assert!(at("c/d.txt").is_file() && !at("yeni/b.txt").exists());
        assert_eq!(desk.remove("c/d.txt")?.1.as_deref(), Some("b"));
        assert!(!at("c/d.txt").exists() && desk.remove("c").is_err());

        let outside = desk.root.join("../disari/x.txt");
        fs::write(&outside, "eski")?;
        desk.write("../disari/x.txt", None, "yeni", false)?;
        let mut copies = vec![desk.vault.join(".aimece/yedek/sohbet-1/1")];
        let mut found = false;
        while let Some(folder) = copies.pop() {
            for entry in fs::read_dir(folder)?.flatten() {
                if entry.path().is_dir() {
                    copies.push(entry.path());
                } else {
                    found |= fs::read_to_string(entry.path())? == "eski";
                }
            }
        }
        assert!(found, "proje dışındaki dosya da yedeklenir");
        Ok(())
    }
}
