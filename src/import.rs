//! Claude Code'un proje klasörü başına tuttuğu hafıza dosyalarını okur.
use crate::workspace::has_credentials;
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

#[derive(Debug, Default)]
pub struct Found {
    pub notes: Vec<Note>,
    /// Gizli bilgi taşıdığı için alınmayan dosyalar.
    pub hidden: usize,
}
#[derive(Debug)]
pub struct Note {
    /// Hafızanın ait olduğu proje klasörü.
    pub folder: PathBuf,
    pub text: String,
    pub detail: String,
}

/// Claude klasör yolundaki harf ve rakam dışındaki her karakteri tireye çevirir.
fn encoded(folder: &str) -> String {
    folder
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}
pub fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join(".claude/projects"))
}

/// `known` uygulamadaki projelerin klasörleridir. Tanınmayan klasör önce konuşma kaydından, sonra diskten
/// bulunur. Diskte de yoksa yalnızca adı kalır.
pub fn read(root: &Path, known: &[String]) -> Found {
    let mut found = Found::default();
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut files: Vec<PathBuf> = std::fs::read_dir(entry.path().join("memory"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.path())
            .filter(|path| path.extension().is_some_and(|end| end == "md"))
            // Yalnızca öteki dosyaların listesidir.
            .filter(|path| path.file_name().is_some_and(|name| name != "MEMORY.md"))
            .collect();
        files.sort();
        if files.is_empty() {
            continue;
        }
        let folder = known
            .iter()
            .find(|folder| encoded(folder).eq_ignore_ascii_case(&name))
            .cloned()
            .or_else(|| recorded(&entry.path(), &name))
            .or_else(|| Some(on_disk(&name)?.to_string_lossy().into_owned()))
            .or_else(|| {
                name.rsplit('-')
                    .find(|part| !part.is_empty())
                    .map(str::to_owned)
            });
        let Some(folder) = folder else { continue };
        for file in files {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Some((text, detail)) = parts(&text) else {
                continue;
            };
            if has_credentials(&text) || has_credentials(&detail) {
                found.hidden += 1;
                continue;
            }
            found.notes.push(Note {
                folder: PathBuf::from(&folder),
                text,
                detail,
            });
        }
    }
    found
}
fn recorded(folder: &Path, name: &str) -> Option<String> {
    let files = std::fs::read_dir(folder).ok()?.flatten();
    for file in files.filter(|file| file.path().extension().is_some_and(|end| end == "jsonl")) {
        let Ok(file) = std::fs::File::open(file.path()) else {
            continue;
        };
        for line in BufReader::new(file).lines().take(40).map_while(Result::ok) {
            let value: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
            if let Some(cwd) = value["cwd"].as_str().filter(|cwd| encoded(cwd) == name) {
                return Some(cwd.to_owned());
            }
        }
    }
    None
}
/// Kısaltılmış adı, gerçek klasör adlarıyla karşılaştırarak yola çevirir: `D--dev-notlar`.
fn on_disk(name: &str) -> Option<PathBuf> {
    match name.split_once("--") {
        Some((drive, rest)) if drive.len() == 1 && cfg!(windows) => {
            below(Path::new(&format!("{drive}:\\")), rest)
        }
        _ => below(Path::new("/"), name.strip_prefix('-')?),
    }
}
fn below(folder: &Path, rest: &str) -> Option<PathBuf> {
    let folders = std::fs::read_dir(folder).ok()?.flatten();
    folders
        .filter(|entry| entry.path().is_dir())
        .find_map(|entry| {
            let name = encoded(&entry.file_name().to_string_lossy());
            let left = rest.strip_prefix(&name)?;
            if left.is_empty() {
                Some(entry.path())
            } else {
                below(&entry.path(), left.strip_prefix('-')?)
            }
        })
}
/// Dosyanın kısa tanımı ve asıl metni.
fn parts(file: &str) -> Option<(String, String)> {
    let file = file.replace("\r\n", "\n");
    let (head, body) = file
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .unwrap_or(("", &file));
    let body = body.trim();
    let about = head
        .lines()
        .find_map(|line| line.strip_prefix("description:"))
        .map(|text| text.trim().trim_matches('"').replace("\\\"", "\""))
        .filter(|text| !text.is_empty())
        .or_else(|| body.lines().next().map(str::to_owned))?;
    let text: String = about.chars().take(400).collect();
    let detail: String = body.chars().take(8_000).collect();
    (!text.trim().is_empty()).then_some((text, detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_notes_are_matched_to_their_projects() {
        let root = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("D--dev-notlar/memory/MEMORY.md", "- liste");
        write(
            "D--dev-notlar/memory/a.md",
            "---\nname: a\ndescription: \"Sunucu 8787'de\"\n---\n\nUzun açıklama.\n",
        );
        write(
            "D--dev-notlar/memory/b.md",
            &format!("---\ndescription: x\n---\nghp_{}", "a1".repeat(18)),
        );
        write("D--dev-oyun/memory/c.md", "Tanımsız not\ndevamı");
        write(
            "D--dev-oyun/1.jsonl",
            "{\"x\":1}\n{\"cwd\":\"D:\\\\dev\\\\oyun\"}\n",
        );
        write("Q--silinen-Tez/memory/d.md", "klasörü silinmiş");
        let mut found = read(root.path(), &["D:\\dev\\notlar".into()]);
        found.notes.sort_by(|a, b| a.folder.cmp(&b.folder));
        assert_eq!((found.notes.len(), found.hidden), (3, 1));
        assert_eq!(found.notes[0].text, "Sunucu 8787'de");
        assert_eq!(found.notes[0].detail, "Uzun açıklama.");
        assert_eq!(found.notes[1].folder, PathBuf::from("D:\\dev\\oyun"));
        assert_eq!(found.notes[1].text, "Tanımsız not");
        assert_eq!(found.notes[2].folder, PathBuf::from("Tez"));
    }

    #[test]
    fn a_folder_is_found_from_its_shortened_name() {
        let root = tempfile::tempdir().unwrap();
        let place = root.path().join("bir iki/Üç-dört");
        std::fs::create_dir_all(&place).unwrap();
        std::fs::create_dir_all(root.path().join("bir")).unwrap();
        assert_eq!(below(root.path(), "bir-iki----d-rt"), Some(place));
        assert_eq!(below(root.path(), "bir-yok"), None);
    }
}
