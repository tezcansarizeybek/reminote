//! Claude Code biçimindeki eklentiler: beceriler, komutlar, yardımcı ajanlar ve MCP sunucuları.
//! İçerikleri uygulama okuyup sunduğu için hangi model yanıtlarsa yanıtlasın kullanılabilir.
//! Eklentilerin kancaları (hooks) çalıştırılmaz.
use crate::{
    commands::Command,
    memory::Result,
    providers,
    run::program,
    tools::{Server, listed},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::Duration,
};

/// Modele gerektiğinde verilen yönerge: beceri veya yardımcı ajan rolü.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skill {
    pub name: String,
    pub about: String,
    pub file: PathBuf,
    /// Eklentinin kökü, yönergedeki değişkenler için.
    pub root: PathBuf,
    /// Model kendiliğinden kullanabilir. Değilse yalnızca `/ad` ile çağrılır.
    pub offered: bool,
}
impl Skill {
    /// Yönergenin tam metni.
    pub fn read(&self, arguments: &str) -> Result<String> {
        let text = std::fs::read_to_string(&self.file)?;
        let body = self.filled(&front(&text).1);
        Ok(crate::commands::expand(&body, arguments))
    }
    fn filled(&self, body: &str) -> String {
        let folder = self.file.parent().unwrap_or(&self.root);
        body.replace("${CLAUDE_PLUGIN_ROOT}", &plain(&self.root))
            .replace("${CLAUDE_SKILL_DIR}", &plain(folder))
    }
}
#[derive(Clone, Debug, Default)]
pub struct Plugin {
    /// Ayarlarda saklanan ad: `eklenti` veya `eklenti@liste`.
    pub id: String,
    pub name: String,
    pub about: String,
    pub root: PathBuf,
    pub skills: Vec<Skill>,
    pub agents: Vec<Skill>,
    pub commands: Vec<Command>,
    pub servers: BTreeMap<String, Server>,
    pub hooks: bool,
    /// Uygulamanın kendi klasörüne kuruldu, buradan silinebilir.
    pub own: bool,
}
impl Plugin {
    /// İçindekilerin kısa dökümü.
    pub fn contents(&self) -> String {
        let count = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}"));
        let mut parts: Vec<String> = [
            count(self.skills.len(), "beceri"),
            count(self.commands.len(), "komut"),
            count(self.agents.len(), "ajan"),
            count(self.servers.len(), "MCP sunucusu"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if self.hooks {
            parts.push("kancaları çalışmaz".into());
        }
        if parts.is_empty() {
            "kullanılabilir içerik yok".into()
        } else {
            parts.join(" · ")
        }
    }
    pub fn is_useful(&self) -> bool {
        !(self.skills.is_empty()
            && self.commands.is_empty()
            && self.agents.is_empty()
            && self.servers.is_empty())
    }
}
/// Listede tanıtılan ama henüz indirilmemiş eklenti.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub name: String,
    pub about: String,
    pub address: String,
    /// Deponun içindeki klasör.
    pub folder: String,
    /// Listenin sabitlediği sürüm.
    pub version: String,
}
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub plugins: Vec<Plugin>,
    pub offers: Vec<Offer>,
    /// Eklentisiz beceriler: kullanıcının ve projenin `.claude/skills` klasörleri.
    pub skills: Vec<Skill>,
}

fn plain(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.strip_prefix("//?/").unwrap_or(&text).to_owned()
}
fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}
fn folders(path: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_dir(path).into_iter().flatten().flatten();
    let mut list: Vec<PathBuf> = list
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    list.sort();
    list
}
fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(
        std::fs::read_to_string(path)
            .ok()?
            .trim_start_matches('\u{feff}'),
    )
    .ok()
}
/// Baştaki `---` bölümünün alanları ve gövde. Katlanmış çok satırlı değerler birleştirilir.
fn front(text: &str) -> (HashMap<String, String>, String) {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let Some((head, body)) = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
    else {
        return (HashMap::new(), text);
    };
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut last = String::new();
    for line in head.lines() {
        if line.starts_with([' ', '\t'])
            && let Some(value) = fields.get_mut(&last)
        {
            value.push(' ');
            value.push_str(line.trim());
        } else if let Some((key, value)) = line.split_once(':') {
            last = key.trim().to_lowercase();
            let value = value.trim();
            let value = if matches!(value, ">" | "|" | ">-" | "|-") {
                ""
            } else {
                value
            };
            fields.insert(last.clone(), value.to_owned());
        }
    }
    for value in fields.values_mut() {
        *value = value.trim().trim_matches(['"', '\'']).to_owned();
    }
    let body = body.split_once('\n').map_or("", |(_, body)| body);
    (fields, body.trim().to_owned())
}
fn skill(file: PathBuf, root: &Path, name: String) -> Option<Skill> {
    if std::fs::metadata(&file).ok()?.len() > 400_000 {
        return None;
    }
    let (fields, body) = front(&std::fs::read_to_string(&file).ok()?);
    let first = body
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let about = fields.get("description").filter(|text| !text.is_empty());
    let about = about.map_or(first.trim_start_matches(['#', ' ']), String::as_str);
    Some(Skill {
        name: fields
            .get("name")
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or(name),
        about: about.chars().take(500).collect(),
        file,
        root: root.to_path_buf(),
        offered: fields
            .get("disable-model-invocation")
            .is_none_or(|value| value != "true"),
    })
}
/// `SKILL.md` taşıyan klasörler. Eşitlenen beceriler birkaç kat içeride durabiliyor.
fn skills(folder: &Path, root: &Path, depth: u8) -> Vec<Skill> {
    let mut list = Vec::new();
    for path in folders(folder) {
        let file = path.join("SKILL.md");
        if file.is_file() {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into());
            list.extend(skill(file, root, name));
        } else if depth > 0 {
            list.extend(skills(&path, root, depth - 1));
        }
    }
    list
}
/// Bildirimde sayılan beceriler. Sayılmamışsa eklentinin `skills` klasörünün tamamı.
fn chosen(root: &Path, about: [Option<&Value>; 2]) -> Vec<Skill> {
    let named = about
        .into_iter()
        .flatten()
        .find_map(|value| match &value["skills"] {
            Value::String(one) => Some(vec![one.clone()]),
            Value::Array(list) => Some(
                list.iter()
                    .filter_map(|one| Some(one.as_str()?.to_owned()))
                    .collect(),
            ),
            _ => None,
        });
    let Some(named) = named else {
        return skills(&root.join("skills"), root, 1);
    };
    let mut list = Vec::new();
    for path in named {
        let path = path.trim_start_matches("./").trim_end_matches('/');
        if path.split(['/', '\\']).any(|part| part == "..") || Path::new(path).is_absolute() {
            continue;
        }
        let folder = root.join(path);
        let file = folder.join("SKILL.md");
        if file.is_file() {
            let name = path.rsplit('/').next().unwrap_or(path);
            list.extend(skill(file, root, name.to_owned()));
        } else {
            list.extend(skills(&folder, root, 1));
        }
    }
    list
}
fn markdown(folder: &Path) -> Vec<(String, PathBuf)> {
    let list = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut list: Vec<(String, PathBuf)> = list
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end == "md"))
        .filter_map(|path| Some((path.file_stem()?.to_str()?.to_owned(), path.clone())))
        .collect();
    list.sort();
    list
}
/// Tek eklentiyi okur. `entry` listedeki tanıtımıdır, bildirimi olmayan eklentide onun yerini tutar.
fn plugin(root: &Path, list: &str, entry: Option<&Value>) -> Option<Plugin> {
    let own = json(&root.join(".claude-plugin/plugin.json"));
    let word = |key: &str| {
        let from = |value: &Value| value[key].as_str().map(str::to_owned);
        own.as_ref().and_then(from).or_else(|| entry.and_then(from))
    };
    if own.is_none() && entry.is_none() {
        return None;
    }
    let name = word("name")?;
    if name.is_empty() || name.contains(['/', '\\', ' ']) {
        return None;
    }
    let mut plugin = Plugin {
        id: if list.is_empty() {
            name.clone()
        } else {
            format!("{name}@{list}")
        },
        about: word("description")
            .unwrap_or_default()
            .chars()
            .take(400)
            .collect(),
        skills: chosen(root, [entry, own.as_ref()]),
        hooks: root.join("hooks/hooks.json").is_file(),
        root: root.to_path_buf(),
        ..Plugin::default()
    };
    for (file_name, file) in markdown(&root.join("agents")) {
        plugin.agents.extend(skill(file, root, file_name));
    }
    for (file_name, file) in markdown(&root.join("commands")) {
        let Some(read) = skill(file, root, file_name.clone()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&read.file) else {
            continue;
        };
        let (fields, body) = front(&text);
        plugin.commands.push(Command {
            name: file_name.to_lowercase(),
            about: read.about.chars().take(90).collect(),
            hint: fields.get("argument-hint").cloned().unwrap_or_default(),
            source: name.clone(),
            prompt: read.filled(&body),
        });
    }
    // Sunucular bildirimde, listede veya ayrı dosyada olabilir.
    let file = json(&root.join(".mcp.json"));
    for source in [own.as_ref(), entry, file.as_ref()].into_iter().flatten() {
        let inner = &source["mcpServers"];
        let is_file = file.as_ref().is_some_and(|file| std::ptr::eq(file, source));
        let servers = if is_file && !inner.is_object() {
            source
        } else {
            inner
        };
        for (server, mut about) in listed(servers) {
            about.fill(&|text| expand_env(&text.replace("${CLAUDE_PLUGIN_ROOT}", &plain(root))));
            plugin.servers.insert(format!("{name}-{server}"), about);
        }
    }
    plugin.name = name;
    Some(plugin)
}
/// `${AD}` ve `${AD:-varsayılan}` yerlerine ortam değişkeninin değerini koyar.
fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let Some((inside, tail)) = after.split_once('}') else {
            out.push_str("${");
            rest = after;
            continue;
        };
        let (name, usual) = inside.split_once(":-").unwrap_or((inside, ""));
        out.push_str(&std::env::var(name).unwrap_or_else(|_| usual.to_owned()));
        rest = tail;
    }
    out.push_str(rest);
    out
}
/// Klasör tek eklenti ya da eklenti listesi olabilir.
fn collect(root: &Path, list: &str, own: bool, shelf: &mut Shelf) {
    let mut add = |found: Option<Plugin>| {
        if let Some(mut found) = found
            && !shelf.plugins.iter().any(|known| known.id == found.id)
        {
            found.own = own;
            shelf.plugins.push(found);
        }
    };
    let Some(market) = json(&root.join(".claude-plugin/marketplace.json")) else {
        add(plugin(root, list, None));
        return;
    };
    let name = market["name"].as_str().unwrap_or(list).to_owned();
    for entry in market["plugins"].as_array().into_iter().flatten() {
        if let Some(path) = entry["source"].as_str() {
            let path = path.trim_start_matches("./");
            // Liste kendi klasörünün dışını gösteremez.
            if !path.split(['/', '\\']).any(|part| part == "..") && !Path::new(path).is_absolute() {
                add(plugin(&root.join(path), &name, Some(entry)));
            }
            continue;
        }
        let source = &entry["source"];
        let word = |value: &Value| value.as_str().unwrap_or("").to_owned();
        let address = match source["source"].as_str() {
            Some("github") => word(&source["repo"]),
            Some("url" | "git-subdir") => word(&source["url"]),
            _ => continue,
        };
        let version = [&source["sha"], &source["ref"]]
            .into_iter()
            .find_map(Value::as_str);
        let offer = Offer {
            name: word(&entry["name"]),
            about: word(&entry["description"]).chars().take(300).collect(),
            folder: word(&source["path"]),
            version: version.unwrap_or("").into(),
            address,
        };
        if place(&offer.address).is_ok() && !offer.name.is_empty() {
            shelf.offers.push(offer);
        }
    }
}
/// Bilgisayardaki bütün eklentiler ve beceriler. Yalnızca okur.
pub fn scan(own: &Path, project: Option<&Path>) -> Shelf {
    let mut shelf = Shelf::default();
    for folder in folders(own) {
        collect(&folder, "", true, &mut shelf);
    }
    if let Some(claude) = home().map(|home| home.join(".claude")) {
        let base = claude.join("plugins");
        let installed = json(&base.join("installed_plugins.json")).unwrap_or_default();
        for (id, places) in installed["plugins"].as_object().into_iter().flatten() {
            let place = places
                .as_array()
                .and_then(|list| list.last())
                .unwrap_or(places);
            if let Some(path) = place["installPath"].as_str() {
                let list = id.split_once('@').map_or("", |(_, list)| list);
                collect(Path::new(path), list, false, &mut shelf);
            }
        }
        for folder in folders(&base.join("synced"))
            .iter()
            .flat_map(|path| folders(path))
        {
            collect(&folder, "claude", false, &mut shelf);
        }
        for folder in folders(&base.join("marketplaces")) {
            collect(&folder, "", false, &mut shelf);
        }
        shelf
            .skills
            .extend(skills(&claude.join("skills"), &claude, 3));
    }
    for folder in project
        .into_iter()
        .flat_map(|root| [".claude/skills", ".agents/skills"].map(|name| (root.join(name), root)))
    {
        // Projenin becerisi aynı adlı kişisel becerinin önüne geçer.
        for one in skills(&folder.0, folder.1, 1) {
            shelf.skills.retain(|known| known.name != one.name);
            shelf.skills.push(one);
        }
    }
    let have: Vec<String> = shelf
        .plugins
        .iter()
        .map(|plugin| plugin.name.clone())
        .collect();
    shelf.offers.retain(|offer| !have.contains(&offer.name));
    shelf.plugins.retain(Plugin::is_useful);
    shelf
}

/// `sahip/depo` veya https adresi.
fn place(address: &str) -> Result<String> {
    let address = address.trim().trim_end_matches('/');
    let clean = |text: &str| {
        text.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/~".contains(c))
            && !text.contains("..")
    };
    if let Some(rest) = address.strip_prefix("https://") {
        if clean(rest) && rest.contains('/') {
            return Ok(address.to_owned());
        }
    } else if clean(address)
        && address.split('/').count() == 2
        && !address.starts_with(['-', '/', '.'])
    {
        return Ok(format!("https://github.com/{address}"));
    }
    Err("GitHub adresini sahip/depo biçiminde veya https:// ile yaz".into())
}
/// Eklentiyi indirir ve klasörünün adını döndürür.
pub async fn install(own: &Path, offer: &Offer) -> Result<String> {
    let git = program("git").ok_or("Eklenti indirmek için git kurulu olmalı")?;
    let address = place(&offer.address)?;
    let last = address
        .rsplit('/')
        .next()
        .unwrap_or("eklenti")
        .trim_end_matches(".git")
        .to_owned();
    let name = if offer.name.is_empty() {
        last
    } else {
        offer.name.clone()
    };
    let safe = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if name.is_empty() || name.starts_with('.') || !name.chars().all(safe) {
        return Err("Eklentinin adı kullanılamıyor".into());
    }
    let target = own.join(&name);
    if target.exists() {
        return Err(format!("{name} zaten kurulu").into());
    }
    std::fs::create_dir_all(own)?;
    let work = tempfile::Builder::new()
        .prefix(".indirme-")
        .tempdir_in(own)?;
    let copy = work.path().join("depo");
    let git = async |args: Vec<String>| -> Result<()> {
        let mut cmd = providers::command(&git, work.path());
        crate::run::hide_secrets(&mut cmd);
        // Kimlik sorma penceresi açılmaz, depodaki bağlantılar düz dosya olarak iner.
        cmd.env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .args(["-c", "core.symlinks=false", "-c", "core.longpaths=true"])
            .args(args);
        let (_keep, cancel) = tokio::sync::watch::channel(false);
        let ended = providers::follow(cmd, Duration::from_secs(180), cancel, &|_| {}).await?;
        if ended.success {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&ended.stderr);
        let line = text.lines().rev().find(|line| !line.trim().is_empty());
        Err(format!("İndirilemedi: {}", line.unwrap_or("bilinmeyen neden")).into())
    };
    let words = |list: &[&str]| {
        list.iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    let copied = plain(&copy);
    let version = offer.version.trim();
    if !version.is_empty() && !version.starts_with('-') {
        git(words(&["init", "-q", &copied])).await?;
        let from = [
            "-C", &copied, "fetch", "-q", "--depth", "1", "--", &address, version,
        ];
        git(words(&from)).await?;
        git(words(&["-C", &copied, "checkout", "-q", "FETCH_HEAD"])).await?;
    } else {
        git(words(&[
            "clone",
            "-q",
            "--depth",
            "1",
            "--no-tags",
            "--",
            &address,
            &copied,
        ]))
        .await?;
    }
    let folder = offer.folder.trim_start_matches("./");
    if folder.split(['/', '\\']).any(|part| part == "..") || Path::new(folder).is_absolute() {
        return Err("Eklentinin klasörü geçersiz".into());
    }
    let found = copy.join(folder);
    let mut shelf = Shelf::default();
    collect(&found, "", true, &mut shelf);
    if shelf.plugins.is_empty() && shelf.offers.is_empty() {
        // Bildirimi olmayan depoda beceriler doğrudan durabilir.
        if skills(&found.join("skills"), &found, 1).is_empty() {
            return Err("Bu depoda Claude Code biçiminde bir eklenti yok".into());
        }
        std::fs::create_dir_all(found.join(".claude-plugin"))?;
        let about = serde_json::json!({"name":name,"description":offer.about});
        std::fs::write(found.join(".claude-plugin/plugin.json"), about.to_string())?;
    }
    std::fs::rename(&found, &target)?;
    Ok(name)
}
/// Yalnızca uygulamanın kendi klasöründeki eklentiyi siler.
pub fn remove(own: &Path, plugin: &Plugin) -> Result<()> {
    let inside = plugin.root.strip_prefix(own).ok().filter(|_| plugin.own);
    let first = inside
        .and_then(|rest| rest.components().next())
        .ok_or("Bu eklenti buradan silinemez")?;
    Ok(std::fs::remove_dir_all(own.join(first))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(base: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let file = base.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
    }

    #[test]
    fn plugins_are_read_with_everything_a_model_can_use() -> Result<()> {
        let folder = tempfile::tempdir()?;
        put(
            folder.path(),
            &[
                (
                    "tek/.claude-plugin/plugin.json",
                    r#"{"name":"tek","description":"Deneme"}"#,
                ),
                (
                    "tek/skills/rapor/SKILL.md",
                    "---\nname: rapor\ndescription: >\n  Rapor\n  yazar\n---\nKök ${CLAUDE_PLUGIN_ROOT}/a\n$ARGUMENTS",
                ),
                (
                    "tek/skills/gizli/SKILL.md",
                    "---\ndisable-model-invocation: true\n---\nx",
                ),
                (
                    "tek/commands/Gonder.md",
                    "---\ndescription: Gönderir\nargument-hint: [ad]\n---\nGönder $1",
                ),
                (
                    "tek/agents/denetci.md",
                    "---\nname: denetci\ndescription: Denetler\n---\nSen denetçisin",
                ),
                ("tek/hooks/hooks.json", "{}"),
                (
                    "tek/.mcp.json",
                    r#"{"uzak":{"type":"http","url":"https://a.b/mcp"},"yerel":{"command":"node","args":["${CLAUDE_PLUGIN_ROOT}/s.js","${YOK_BU:-9}"]}}"#,
                ),
                (
                    "liste/.claude-plugin/marketplace.json",
                    r#"{"name":"pazar","plugins":[
                    {"name":"ic","source":"./ic","description":"İçeride"},
                    {"name":"kacak","source":"../tek"},
                    {"name":"secili","source":"./","skills":["./skills/x"]},
                    {"name":"dis","source":{"source":"git-subdir","url":"https://github.com/a/b.git","path":"p","sha":"abc"}},
                    {"name":"kotu","source":{"source":"url","url":"file:///c"}}]}"#,
                ),
                ("liste/ic/commands/a.md", "yap"),
                ("liste/skills/x/SKILL.md", "x"),
                ("liste/skills/y/SKILL.md", "y"),
            ],
        );
        let shelf = scan(folder.path(), None);
        let own: Vec<&Plugin> = shelf.plugins.iter().filter(|plugin| plugin.own).collect();
        assert_eq!(
            own.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["ic@pazar", "secili@pazar", "tek"]
        );
        assert_eq!(own[1].skills.len(), 1, "yalnızca sayılan beceri");
        let one = own[2];
        assert!(
            one.contents()
                .starts_with("2 beceri · 1 komut · 1 ajan · 2 MCP")
        );
        let report = one
            .skills
            .iter()
            .find(|skill| skill.name == "rapor")
            .unwrap();
        assert_eq!(report.about, "Rapor yazar");
        let text = report.read("ocak")?;
        assert!(text.contains("/tek/a") && text.ends_with("ocak"));
        assert!(
            !one.skills
                .iter()
                .find(|skill| skill.name == "gizli")
                .unwrap()
                .offered
        );
        assert_eq!(
            (one.commands[0].name.as_str(), one.commands[0].hint.as_str()),
            ("gonder", "[ad]")
        );
        assert!(one.servers.contains_key("tek-uzak") && one.servers.contains_key("tek-yerel"));
        assert!(format!("{:?}", one.servers["tek-yerel"]).contains("/tek/s.js\", \"9\""));
        assert!(
            shelf
                .offers
                .iter()
                .any(|offer| offer.name == "dis" && offer.version == "abc")
        );
        assert!(!shelf.offers.iter().any(|offer| offer.name == "kotu"));
        remove(folder.path(), one)?;
        assert!(!folder.path().join("tek").exists() && folder.path().join("liste").exists());
        Ok(())
    }

    #[test]
    fn only_plain_addresses_are_downloaded() {
        assert_eq!(place("a/b").unwrap(), "https://github.com/a/b");
        assert!(place("https://github.com/a/b.git").is_ok());
        for bad in [
            "--upload-pack=x/y",
            "file:///a/b",
            "a",
            "../b",
            "https://a/b?x=$(y)",
            "ext::sh/x",
        ] {
            assert!(place(bad).is_err(), "{bad}");
        }
    }

    #[test]
    #[ignore = "reads this computer"]
    fn plugins_of_this_computer_are_listed() {
        let start = std::time::Instant::now();
        let shelf = scan(Path::new("yok"), None);
        println!(
            "{:?} · {} eklenti, {} öneri, {} beceri",
            start.elapsed(),
            shelf.plugins.len(),
            shelf.offers.len(),
            shelf.skills.len()
        );
        for plugin in &shelf.plugins {
            println!("{} · {}", plugin.id, plugin.contents());
        }
    }

    #[tokio::test]
    #[ignore = "needs the network"]
    async fn a_plugin_is_installed_from_github() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let offer = Offer {
            address: "anthropics/skills".into(),
            ..Offer::default()
        };
        println!("{}", install(folder.path(), &offer).await?);
        let shelf = scan(folder.path(), None);
        for plugin in shelf.plugins.iter().filter(|plugin| plugin.own) {
            println!("{} · {}", plugin.id, plugin.contents());
        }
        assert!(shelf.plugins.iter().any(|plugin| plugin.own));
        Ok(())
    }
}
