//! Sohbet kutusundaki `/` komutları. Konuşmayı uygulama tuttuğu için hepsi her sağlayıcıda aynı çalışır.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub name: String,
    pub about: String,
    /// Komuttan sonra yazılabilecekler.
    pub hint: String,
    /// Dosyadan gelen komutun ait olduğu istemci, yerleşik komutta boştur.
    pub source: String,
    /// Modele gidecek istem. Boşsa komutu uygulama kendisi yapar.
    pub prompt: String,
}

const INIT: &str = "Study this project and write an AGENTS.md file in its root for coding agents. If the file exists, improve it instead of starting over. Cover the commands to build, run, lint and test (including a single test), the high level structure that is not obvious from the file list, and the conventions the code really follows. Check commands before you write them down. Leave out generic advice.";
const REVIEW: &str = "Review the code changes and report real problems only. Use git status and git diff to see uncommitted work, or the target given here if there is one: $ARGUMENTS\nRead the surrounding code before judging. For each finding give the file and line, what goes wrong and in which situation, and a short fix. Order by severity. Do not change files. If you find nothing, say so.";
const SECURITY: &str = "Do a security review of the pending changes in this project, or of the target given here if there is one: $ARGUMENTS\nUse git diff and read the code around it. Look for injection, broken access checks, leaked secrets, unsafe file or network access and unsafe deserialization. Report only issues that can really be exploited, with file, line, the attack and the fix. Do not change files.";
const BRANCH: &str = "Create a new git branch in this project and switch to it. Its name or purpose: $ARGUMENTS\nLook at git status and the existing branch names first and follow their naming style. Uncommitted changes must stay as they are, never discard or commit them. If a branch with this name exists, ask before you do anything. Report the new branch and what it starts from.";
const RECAP: &str = "Summarize in at most five short lines where we are: the goal, what is done, and what is still open.";

pub fn builtin() -> Vec<Command> {
    [
        (
            "compact",
            "Konuşmayı özetleyip bağlamda yer açar",
            "[neye odaklansın]",
            "",
        ),
        ("clear", "Yeni ve boş bir sohbet açar", "", ""),
        ("model", "Kullanılacak modeli seçer", "<model>", ""),
        ("effort", "Düşünme seviyesini ayarlar", "<seviye>", ""),
        ("usage", "Hesapların kalan limitlerini gösterir", "", ""),
        (
            "context",
            "Konuşmanın bağlamda kapladığı yeri gösterir",
            "",
            "",
        ),
        (
            "undo",
            "Son yanıtın dosya değişikliklerini geri alır",
            "",
            "",
        ),
        ("rename", "Sohbetin adını değiştirir", "<ad>", ""),
        (
            "fork",
            "Konuşmayı yeni bir sohbette dallandırır",
            "[ad]",
            "",
        ),
        (
            "pin",
            "Sohbeti listenin üstüne sabitler veya bırakır",
            "",
            "",
        ),
        (
            "branch",
            "Projede yeni bir git dalı açar ve ona geçer",
            "<dal adı>",
            BRANCH,
        ),
        (
            "review",
            "Kod değişikliklerini inceler",
            "[dal, dosya veya PR]",
            REVIEW,
        ),
        (
            "security-review",
            "Değişiklikleri güvenlik açısından inceler",
            "[hedef]",
            SECURITY,
        ),
        (
            "init",
            "Projeyi anlatan AGENTS.md dosyasını yazar",
            "",
            INIT,
        ),
        ("recap", "Nerede kaldığımızı özetler", "", RECAP),
        ("help", "Komutları listeler", "", ""),
    ]
    .map(|(name, about, hint, prompt)| Command {
        name: name.into(),
        about: about.into(),
        hint: hint.into(),
        source: String::new(),
        prompt: prompt.into(),
    })
    .into()
}

/// İstemcilerin özel komut klasörlerindeki Markdown dosyaları. Projedeki dosya kişisel olanın önüne geçer.
pub fn all(root: Option<&Path>) -> Vec<Command> {
    let mut list = builtin();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    for base in root.into_iter().chain(home.as_deref()) {
        for (folder, source) in [
            (".claude/commands", "Claude"),
            (".codex/prompts", "GPT"),
            (".opencode/command", "OpenCode"),
            (".opencode/commands", "OpenCode"),
            (".config/opencode/command", "OpenCode"),
            (".config/opencode/commands", "OpenCode"),
        ] {
            let files = std::fs::read_dir(base.join(folder)).into_iter().flatten();
            let mut files: Vec<PathBuf> = files.flatten().map(|entry| entry.path()).collect();
            files.sort();
            for file in files.iter().take(200) {
                if let Some(command) = read(file, source)
                    && !list.iter().any(|known| known.name == command.name)
                {
                    list.push(command);
                }
            }
        }
    }
    list
}
fn read(file: &Path, source: &str) -> Option<Command> {
    if file.extension()? != "md" || std::fs::metadata(file).ok()?.len() > 60_000 {
        return None;
    }
    let name = file.file_stem()?.to_str()?.to_lowercase();
    let text = std::fs::read_to_string(file).ok()?.replace("\r\n", "\n");
    let (head, body) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .unwrap_or(("", &text));
    let field = |key: &str| {
        let line = head.lines().find_map(|line| line.strip_prefix(key))?;
        Some(line.trim().trim_matches(['"', '\'']).to_owned())
    };
    let body = body.trim();
    let first = body.lines().find(|line| !line.trim().is_empty())?;
    Some(Command {
        about: field("description:").unwrap_or_else(|| {
            first
                .trim_start_matches(['#', ' '])
                .chars()
                .take(90)
                .collect()
        }),
        hint: field("argument-hint:").unwrap_or_default(),
        source: source.into(),
        prompt: body.to_owned(),
        name,
    })
}

/// `/ad gerisi` biçimindeki mesajı ayırır. `/home/x` gibi yollar komut sayılmaz.
pub fn parse(text: &str) -> Option<(&str, &str)> {
    let rest = text.trim().strip_prefix('/')?;
    let (name, arguments) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | ':');
    (!name.is_empty() && name.chars().all(plain)).then_some((name, arguments.trim()))
}

/// İstemdeki `$ARGUMENTS` ve `$1` gibi yerleri doldurur. Yer yoksa yazılanlar sona eklenir.
pub fn expand(prompt: &str, arguments: &str) -> String {
    let mut text = prompt.to_owned();
    let mut used = text.contains("$ARGUMENTS");
    let words: Vec<&str> = arguments.split_whitespace().collect();
    for n in (1..=9).rev() {
        let mark = format!("${n}");
        if text.contains(&mark) {
            used = true;
            text = text.replace(&mark, words.get(n - 1).copied().unwrap_or(""));
        }
    }
    text = text.replace("$ARGUMENTS", arguments);
    if !used && !arguments.is_empty() {
        text.push_str(&format!("\n\n{arguments}"));
    }
    text
}

/// Düşünme seviyesinin Türkçe veya İngilizce adı.
pub fn level(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_lowercase().as_str() {
        "otomatik" | "auto" => "",
        "kapalı" | "kapali" | "none" | "off" => "none",
        "en az" | "minimal" => "minimal",
        "düşük" | "dusuk" | "low" => "low",
        "orta" | "medium" => "medium",
        "yüksek" | "yuksek" | "high" => "high",
        "çok yüksek" | "cok yuksek" | "xhigh" => "xhigh",
        "en yüksek" | "en yuksek" | "max" => "max",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_told_apart_from_paths_and_filled_in() {
        assert_eq!(
            parse("/compact testlere odaklan"),
            Some(("compact", "testlere odaklan"))
        );
        assert_eq!(parse(" /usage "), Some(("usage", "")));
        assert_eq!(parse("/home/x dosyasına bak"), None);
        assert_eq!(parse("a /b"), None);
        assert_eq!(
            expand("Bak: $1, hepsi: $ARGUMENTS", "a b"),
            "Bak: a, hepsi: a b"
        );
        assert_eq!(expand("Bak", "a b"), "Bak\n\na b");
        assert_eq!(level("Yüksek"), Some("high"));
        assert_eq!(level("bilinmeyen"), None);
    }

    #[test]
    fn project_command_files_join_the_list() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let place = folder.path().join(".claude/commands");
        std::fs::create_dir_all(&place)?;
        let text =
            "---\ndescription: \"Yayın notu yazar\"\nargument-hint: [sürüm]\n---\n$1 için not yaz";
        std::fs::write(place.join("Yayin.md"), text)?;
        std::fs::write(place.join("compact.md"), "başka")?;
        std::fs::write(place.join("not.txt"), "x")?;
        let list = all(Some(folder.path()));
        let own = list.iter().find(|command| command.name == "yayin").unwrap();
        assert_eq!(
            (own.about.as_str(), own.source.as_str()),
            ("Yayın notu yazar", "Claude")
        );
        assert_eq!(expand(&own.prompt, "v2"), "v2 için not yaz");
        let compact: Vec<_> = list.iter().filter(|c| c.name == "compact").collect();
        assert!(
            compact.len() == 1 && compact[0].source.is_empty(),
            "yerleşik komut korunur"
        );
        Ok(())
    }
}
