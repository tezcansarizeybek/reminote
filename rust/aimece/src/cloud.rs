//! Hesap ve cihazlar arası eşitleme. Kayıtlar Firestore'da `users/{hesap}/records` altındadır,
//! erişimi `firestore.rules` sınırlar. Proje dosyaları, komut çıktıları ve istemci girişleri gönderilmez.
use crate::{
    chat::{Chat, Entry},
    memory::{Memory, Result},
    model::{AgentSettings, Company},
    workspace::has_credentials,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    hash::{BuildHasher, Hasher},
    time::Duration,
};

/// Uygulamanın kendi Firebase kimliği. Gizli değildir, erişimi kurallar ve hesap girişi korur.
const KEY: &str = "AIzaSyCEXH3yDmPQ2xZEKBId2gsqpwEn5EA6Ltw";
const PROJECT: &str = "aimece-app";

/// The Firebase project the cloud client talks to. Standalone AImece uses its own project; the
/// Reminote desktop shell hands over Reminote's config so both share one account and Firestore.
#[derive(Clone, Debug)]
pub struct Firebase {
    pub key: String,
    pub project: String,
}
impl Firebase {
    fn builtin() -> Self {
        Self {
            key: KEY.to_owned(),
            project: PROJECT.to_owned(),
        }
    }
}
static FIREBASE: std::sync::OnceLock<std::sync::RwLock<Firebase>> = std::sync::OnceLock::new();
fn firebase() -> Firebase {
    FIREBASE
        .get_or_init(|| std::sync::RwLock::new(Firebase::builtin()))
        .read()
        .unwrap()
        .clone()
}
/// Points sign-in, token refresh and Firestore at another Firebase project.
pub fn configure(fb: Firebase) {
    *FIREBASE
        .get_or_init(|| std::sync::RwLock::new(Firebase::builtin()))
        .write()
        .unwrap() = fb;
}

/// The account bundle the Reminote shell writes for this process (`REMINOTE_SESSION_FILE`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SharedSession {
    uid: String,
    email: Option<String>,
    refresh_token: String,
    api_key: String,
    project_id: String,
}

/// Reads the handed-off Reminote account together with the Firebase config it belongs to.
/// Returns None when the shell did not provide a session (standalone AImece or signed out).
pub fn shared_session() -> Option<(Firebase, Account)> {
    let path = match std::env::var_os("REMINOTE_SESSION_FILE") {
        Some(path) => std::path::PathBuf::from(path),
        // Also accept a copy next to AImece's own database, for launches without the env var.
        None => crate::memory::data_folder()
            .ok()?
            .join("reminote-session.json"),
    };
    let text = std::fs::read_to_string(path).ok()?;
    let session: SharedSession = serde_json::from_str(&text).ok()?;
    if session.uid.is_empty()
        || session.refresh_token.is_empty()
        || session.api_key.is_empty()
        || session.project_id.is_empty()
    {
        return None;
    }
    let account = Account {
        uid: session.uid,
        email: session.email.unwrap_or_default(),
        refresh: session.refresh_token,
    };
    Some((
        Firebase {
            key: session.api_key,
            project: session.project_id,
        },
        account,
    ))
}

/// Whether a hand-off channel is configured for this process even if the file is momentarily absent.
pub fn session_channel() -> bool {
    std::env::var_os("REMINOTE_SESSION_FILE").is_some()
        || crate::memory::data_folder()
            .map(|d| d.join("reminote-session.json").exists())
            .unwrap_or(false)
}
/// Yalnızca bu cihaza ait ayarlar: dosya yolları, başlatma komutları ve izinler.
const OWN: [&str; 7] = [
    "executables",
    "no_sign_in",
    "servers",
    "server_env",
    "mcp",
    "plugins",
    "full_access",
];
/// Kural ve veritabanı sınırının altında kalan en büyük kayıt.
const LARGEST: usize = 850_000;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Account {
    pub uid: String,
    pub email: String,
    /// Crate-visible so the office can detect a changed hand-off token; never shown in the UI.
    pub(crate) refresh: String,
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Kind {
    // Sıra önemlidir: bilgi ve sohbetten önce projeleri yerleşir.
    Settings,
    Project,
    Fact,
    Chat,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Project => "project",
            Self::Fact => "fact",
            Self::Chat => "chat",
        }
    }
    fn read(name: &str) -> Option<Self> {
        [Self::Settings, Self::Project, Self::Fact, Self::Chat]
            .into_iter()
            .find(|kind| kind.name() == name)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub key: String,
    pub kind: Kind,
    /// Ait olduğu projenin anahtarı. Her projede geçerli bilgide boştur.
    pub project: String,
    pub data: String,
    pub touched: i64,
    pub gone: bool,
}
/// Yerel kaydın buluttaki karşılığı.
#[derive(Clone, Debug, Default)]
pub struct Link {
    pub kind: String,
    pub key: String,
    /// Boşsa kayıt bu cihazda yok ve yeniden getirilmez.
    pub local: Option<i64>,
    /// Son eşitlenen hâlin izi. Farklıysa yerelde değişmiştir.
    pub mark: String,
    pub project: String,
}
/// Gönderilecek kayıt ve başarılı olunca yazılacak bağlantı.
#[derive(Clone, Debug)]
pub struct Item {
    pub record: Record,
    link: Link,
}

// Sunucu

fn base(service: &str) -> String {
    // Geliştirme sürümünde yerel öykünücü kullanılabilir.
    let local = cfg!(debug_assertions) && std::env::var_os("AIMECE_EMULATOR").is_some();
    match (local, service) {
        (true, "firestore") => "http://127.0.0.1:8085".into(),
        (true, service) => format!("http://127.0.0.1:9099/{service}.googleapis.com"),
        (false, service) => format!("https://{service}.googleapis.com"),
    }
}
/// Hesap artık geçerli değil, yeniden giriş gerekir.
pub const EXPIRED: &str = "Oturumun süresi doldu. Yeniden giriş yap";

async fn send(request: reqwest::RequestBuilder) -> Result<Value> {
    let response = request.send().await;
    let response = response.map_err(|_| "Sunucuya ulaşılamadı. İnternet bağlantını kontrol et")?;
    let good = response.status().is_success();
    let value: Value = response.json().await.unwrap_or_default();
    if good {
        return Ok(value);
    }
    let error = if value.is_array() { &value[0] } else { &value }["error"].clone();
    let code = error["message"].as_str().unwrap_or("");
    let text = match code.split([' ', ':']).next().unwrap_or("") {
        "EMAIL_EXISTS" => "Bu e-postayla bir hesap zaten var. Giriş yap",
        "INVALID_LOGIN_CREDENTIALS" | "EMAIL_NOT_FOUND" | "INVALID_PASSWORD" => {
            "E-posta veya parola yanlış"
        }
        "WEAK_PASSWORD" => "Parola en az 6 karakter olmalı",
        "INVALID_EMAIL" | "MISSING_EMAIL" => "E-posta adresi geçerli değil",
        "TOO_MANY_ATTEMPTS_TRY_LATER" => "Çok fazla deneme yapıldı. Biraz sonra yeniden dene",
        "USER_DISABLED" | "USER_NOT_FOUND" | "TOKEN_EXPIRED" | "INVALID_REFRESH_TOKEN" => EXPIRED,
        _ => return Err(format!("Eşitleme sunucusu hata verdi: {}", brief(code)).into()),
    };
    Err(text.into())
}
fn brief(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(160)
        .collect()
}
fn client() -> Result<reqwest::Client> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(40));
    Ok(client.build()?)
}
pub async fn sign_in(email: &str, password: &str, new: bool) -> Result<Account> {
    let action = if new { "signUp" } else { "signInWithPassword" };
    let key = firebase().key;
    let url = format!("{}/v1/accounts:{action}?key={key}", base("identitytoolkit"));
    let body = json!({"email":email,"password":password,"returnSecureToken":true});
    let reply = send(client()?.post(url).json(&body)).await?;
    let text = |name: &str| reply[name].as_str().unwrap_or("").to_owned();
    let account = Account {
        uid: text("localId"),
        email: text("email"),
        refresh: text("refreshToken"),
    };
    if account.uid.is_empty() || account.refresh.is_empty() {
        return Err("Giriş tamamlanamadı".into());
    }
    Ok(account)
}
pub async fn reset_password(email: &str) -> Result<()> {
    let key = firebase().key;
    let url = format!(
        "{}/v1/accounts:sendOobCode?key={key}",
        base("identitytoolkit")
    );
    let body = json!({"requestType":"PASSWORD_RESET","email":email});
    let request = client()?.post(url).header("X-Firebase-Locale", "tr");
    send(request.json(&body)).await?;
    Ok(())
}
/// Bir saatlik erişim anahtarı. Yenileme anahtarı değişmişse hesaba yazılır.
async fn access(account: &mut Account) -> Result<String> {
    let key = firebase().key;
    let url = format!("{}/v1/token?key={key}", base("securetoken"));
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", account.refresh.as_str()),
    ];
    let reply = send(client()?.post(url).form(&form)).await?;
    if let Some(refresh) = reply["refresh_token"].as_str() {
        account.refresh = refresh.to_owned();
    }
    let token = reply["id_token"].as_str().ok_or(EXPIRED)?;
    Ok(token.to_owned())
}
fn documents() -> String {
    let project = firebase().project;
    format!("projects/{project}/databases/(default)/documents")
}
/// Buluttan gelenler ve sonraki eşitlemenin başlayacağı an.
#[derive(Debug, Default)]
pub struct Pull {
    pub account: Account,
    pub token: String,
    pub records: Vec<Record>,
    pub cursor: String,
}
pub async fn pull(mut account: Account, cursor: String) -> Result<Pull> {
    const PAGE: usize = 20;
    let token = access(&mut account).await?;
    let client = client()?;
    let place = format!("{}/users/{}", documents(), account.uid);
    let url = format!("{}/v1/{place}:runQuery", base("firestore"));
    let mut pull = Pull {
        cursor,
        ..Pull::default()
    };
    let mut last: Option<(String, String)> = None;
    loop {
        let mut query = json!({"from":[{"collectionId":"records"}],"limit":PAGE,
            "orderBy":[{"field":{"fieldPath":"saved"}},{"field":{"fieldPath":"__name__"}}]});
        if !pull.cursor.is_empty() && last.is_none() {
            query["where"] = json!({"fieldFilter":{"field":{"fieldPath":"saved"},
                "op":"GREATER_THAN","value":{"timestampValue":pull.cursor}}});
        }
        if let Some((saved, name)) = &last {
            query["startAt"] = json!({"before":false,
                "values":[{"timestampValue":saved},{"referenceValue":name}]});
        }
        let request = client.post(&url).bearer_auth(&token);
        let reply = send(request.json(&json!({"structuredQuery":query}))).await?;
        let list: Vec<&Value> = reply
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| &row["document"])
            .filter(|document| document.is_object())
            .collect();
        for document in &list {
            let name = document["name"].as_str().unwrap_or("");
            let saved = document["fields"]["saved"]["timestampValue"].as_str();
            last = Some((saved.unwrap_or("").to_owned(), name.to_owned()));
            pull.records.extend(read(document));
        }
        if list.len() < PAGE {
            break;
        }
    }
    if let Some((saved, _)) = last {
        pull.cursor = saved;
    }
    pull.account = account;
    pull.token = token;
    Ok(pull)
}
fn read(document: &Value) -> Option<Record> {
    let fields = &document["fields"];
    let text = |name: &str| fields[name]["stringValue"].as_str().map(str::to_owned);
    Some(Record {
        key: document["name"].as_str()?.rsplit('/').next()?.to_owned(),
        kind: Kind::read(&text("kind")?)?,
        project: text("project")?,
        data: text("data")?,
        touched: fields["touched"]["integerValue"].as_str()?.parse().ok()?,
        gone: fields["gone"]["booleanValue"].as_bool()?,
    })
}
pub async fn push(uid: &str, token: &str, records: &[Record]) -> Result<()> {
    let url = format!("{}/v1/{}:commit", base("firestore"), documents());
    let client = client()?;
    let mut rest = records;
    while !rest.is_empty() {
        // Tek istekte en çok 100 kayıt ve birkaç MB gider.
        let mut size = 0;
        let count = rest
            .iter()
            .take(100)
            .take_while(|record| {
                size += record.data.len();
                size <= 4_000_000
            })
            .count()
            .max(1);
        let (part, later) = rest.split_at(count);
        let writes: Vec<Value> = part
            .iter()
            .map(|record| {
                json!({
                    "update":{"name":format!("{}/users/{uid}/records/{}", documents(), record.key),
                        "fields":{
                            "kind":{"stringValue":record.kind.name()},
                            "project":{"stringValue":record.project},
                            "data":{"stringValue":record.data},
                            "touched":{"integerValue":record.touched.to_string()},
                            "gone":{"booleanValue":record.gone}}},
                    "updateTransforms":[{"fieldPath":"saved","setToServerValue":"REQUEST_TIME"}]})
            })
            .collect();
        let request = client.post(&url).bearer_auth(token);
        send(request.json(&json!({"writes":writes}))).await?;
        rest = later;
    }
    Ok(())
}

// Yerel kayıtlarla karşılaştırma

fn new_key() -> String {
    let part = || std::hash::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}
fn print(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    hash.iter().take(12).map(|b| format!("{b:02x}")).collect()
}
/// Cihazlar arası taşınan ayarlar.
fn settings(store: &Memory) -> Result<String> {
    let mut company = serde_json::to_value(store.company()?)?;
    if let Some(company) = company.as_object_mut() {
        company.retain(|name, _| !OWN.contains(&name.as_str()));
    }
    let (all, count) = (store.saved_profiles()?, store.settings()?.len());
    Ok(json!({"company":company,"agents":all,"count":count}).to_string())
}
fn apply_settings(store: &mut Memory, data: &str) -> Result<()> {
    let data: Value = serde_json::from_str(data)?;
    let mut company = serde_json::to_value(store.company()?)?;
    if let (Some(own), Some(new)) = (company.as_object_mut(), data["company"].as_object()) {
        for (name, value) in new {
            // Yabancı kayıt bu cihazın izinlerini ve komutlarını değiştiremez.
            if !OWN.contains(&name.as_str()) && own.contains_key(name) {
                own.insert(name.clone(), value.clone());
            }
        }
    }
    let company: Company = serde_json::from_value(company)?;
    let agents: Vec<AgentSettings> = serde_json::from_value(data["agents"].clone())?;
    let count = data["count"].as_u64().unwrap_or(5) as usize;
    if agents.is_empty() {
        return Err("Eşitlenen ayarlar okunamadı".into());
    }
    let count = count.clamp(1, agents.len());
    store.save_company(&company)?;
    store.save_settings(&agents)?;
    store.save_settings(&agents[..count])
}
/// Sohbetin buluta giden hâli: konuşma ve adım başlıkları. Dosya içerikleri, komut çıktıları
/// ve gizli bilgi taşıyan satırlar cihazda kalır.
fn slim(chat: &Chat) -> Chat {
    let clean = |text: &str| {
        if !has_credentials(text) {
            return text.to_owned();
        }
        let lines = text.lines().map(|line| {
            if has_credentials(line) {
                "[gizli satır]"
            } else {
                line
            }
        });
        let text = lines.collect::<Vec<_>>().join("\n");
        // Anahtar birkaç satıra yayılmışsa satır satır ayıklamak yetmez.
        if text.contains("[gizli satır]") && !text.contains("-----") {
            text
        } else {
            "[gizli bilgi]".to_owned()
        }
    };
    let entries = chat.entries.iter().map(|entry| Entry {
        who: entry.who,
        text: clean(&entry.text),
        model: entry.model.clone(),
        milliseconds: entry.milliseconds,
        failed: entry.failed,
        ..Entry::default()
    });
    Chat {
        title: clean(&chat.title),
        entries: entries.collect(),
        summary: clean(&chat.summary),
        origin: clean(&chat.origin),
        ..chat.clone()
    }
}
/// Gelen sohbeti yereldekinin üstüne koyar. Bu cihazdaki ayrıntılar ve geri alma bilgisi korunur.
/// İki cihazda ayrı ayrı sürdürülmüşse `None` döner.
fn merge(local: &Chat, remote: Chat, changed: bool) -> Option<Chat> {
    let shared = slim(local);
    let same = |a: &Entry, b: &Entry| a.who == b.who && a.text == b.text;
    let common = shared
        .entries
        .iter()
        .zip(&remote.entries)
        .take_while(|(a, b)| same(a, b))
        .count();
    if changed && common < local.entries.len().min(remote.entries.len()) {
        return None;
    }
    if changed && local.entries.len() > remote.entries.len() {
        return Some(local.clone());
    }
    let mut entries = remote.entries;
    entries.splice(..common, local.entries[..common].iter().cloned());
    Some(Chat {
        id: local.id,
        entries,
        ..remote
    })
}

/// Projenin adı uygulamada değişmez. Bağlantıdaki ad farklıysa numara, kaldırılmış projeden yenisine
/// geçmiştir: eski kayıt kendi adıyla bulutta kalır, yenisi ayrı bir kayıt olur.
fn part_reused(store: &Memory) -> Result<Vec<Item>> {
    let projects = store.projects()?;
    let mut list = Vec::new();
    for old in store.links()? {
        let reused = old.kind == Kind::Project.name()
            && projects.iter().any(|project| {
                Some(project.id) == old.local
                    && project.name.to_lowercase() != old.mark.to_lowercase()
            });
        if !reused {
            continue;
        }
        let link = Link { local: None, ..old };
        store.link(&link)?;
        list.push(Item {
            record: Record {
                key: link.key.clone(),
                kind: Kind::Project,
                project: String::new(),
                data: json!({"name":link.mark}).to_string(),
                touched: crate::memory::now(),
                gone: false,
            },
            link,
        });
    }
    Ok(list)
}

/// Yerelde değişen, eklenen ve silinen kayıtlar.
pub fn outgoing(store: &mut Memory, chats: bool) -> Result<Vec<Item>> {
    let mut list = part_reused(store)?;
    let links = store.links()?;
    let link = |kind: Kind, id: i64| {
        links
            .iter()
            .find(|link| link.kind == kind.name() && link.local == Some(id))
    };
    let now = crate::memory::now();
    let mut item = |kind: Kind, id: i64, project: &str, mark: String, data: String, touched| {
        let old = link(kind, id);
        if old.is_some_and(|old| old.mark == mark && old.project == project) {
            return old.map(|old| old.key.clone()).unwrap_or_default();
        }
        let key = old.map_or_else(
            || match kind {
                Kind::Settings => "settings".to_owned(),
                _ => new_key(),
            },
            |old| old.key.clone(),
        );
        list.push(Item {
            record: Record {
                key: key.clone(),
                kind,
                project: project.to_owned(),
                data,
                touched,
                gone: false,
            },
            link: Link {
                kind: kind.name().into(),
                key: key.clone(),
                local: Some(id),
                mark,
                project: project.to_owned(),
            },
        });
        key
    };
    let data = settings(store)?;
    item(Kind::Settings, 0, "", print(&data), data, now);
    let mut keys = BTreeMap::new();
    let projects = store.projects()?;
    for project in &projects {
        let data = json!({"name":project.name}).to_string();
        let key = item(
            Kind::Project,
            project.id,
            "",
            project.name.clone(),
            data,
            now,
        );
        keys.insert(project.id, key);
    }
    let facts = store.all_facts()?;
    for (project, fact) in &facts {
        let place = project.and_then(|id| keys.get(&id)).map_or("", |key| key);
        if project.is_some() && place.is_empty() {
            continue;
        }
        let data = json!({"text":fact.text,"detail":fact.detail,"source":fact.source});
        let mark = fact.touched.to_string();
        item(
            Kind::Fact,
            fact.id,
            place,
            mark,
            data.to_string(),
            fact.touched,
        );
    }
    let talks = store.chat_times()?;
    for (id, project, touched) in talks.iter().filter(|_| chats) {
        let Some(place) = keys.get(project) else {
            continue;
        };
        let mark = touched.to_string();
        if link(Kind::Chat, *id).is_some_and(|old| old.mark == mark) {
            continue;
        }
        let data = serde_json::to_string(&slim(&store.chat(*id)?))?;
        // Sığmayan sohbet yalnızca bu cihazda kalır.
        if data.len() <= LARGEST {
            item(Kind::Chat, *id, place, mark, data, *touched);
        }
    }
    for old in &links {
        let Some(id) = old.local else { continue };
        let here = match Kind::read(&old.kind) {
            Some(Kind::Project) => projects.iter().any(|project| project.id == id),
            Some(Kind::Fact) => facts.iter().any(|(_, fact)| fact.id == id),
            Some(Kind::Chat) => talks.iter().any(|(chat, ..)| *chat == id),
            _ => true,
        };
        if here {
            continue;
        }
        // Projeyi bu cihazdan kaldırmak öteki cihazlardaki kayıtlarını silmez.
        let kept = old.project.is_empty() || keys.values().any(|key| *key == old.project);
        if old.kind == Kind::Project.name() || !kept {
            store.link(&Link {
                local: None,
                ..old.clone()
            })?;
            continue;
        }
        let Some(kind) = Kind::read(&old.kind) else {
            continue;
        };
        list.push(Item {
            record: Record {
                key: old.key.clone(),
                kind,
                project: old.project.clone(),
                data: String::new(),
                touched: now,
                gone: true,
            },
            link: Link {
                local: None,
                ..old.clone()
            },
        });
    }
    Ok(list)
}
/// Gönderilenlerin yerel karşılığını yazar.
pub fn sent(store: &Memory, items: &[Item]) -> Result<()> {
    for item in items {
        store.link(&item.link)?;
    }
    Ok(())
}
/// Bu cihazdan kaldırılıp yeniden eklenen proje varsa bulutta kalan kayıtları da geri istenir.
pub fn revive(store: &Memory) -> Result<bool> {
    let links = store.links()?;
    let mut found = false;
    for project in store.projects()? {
        let linked = |link: &&Link| link.kind == Kind::Project.name();
        if links
            .iter()
            .filter(linked)
            .any(|link| link.local == Some(project.id))
        {
            continue;
        }
        let old = links.iter().filter(linked).find(|link| {
            link.local.is_none() && link.mark.to_lowercase() == project.name.to_lowercase()
        });
        if let Some(old) = old {
            store.link(&Link {
                local: Some(project.id),
                mark: project.name.clone(),
                ..old.clone()
            })?;
            store.unlink(&old.key)?;
            found = true;
        }
    }
    Ok(found)
}

/// Gelen kayıtları yerele işler. Ayarlar değiştiyse doğru döner.
pub fn incoming(store: &mut Memory, mut records: Vec<Record>, chats: bool) -> Result<bool> {
    records.sort_by_key(|record| record.kind);
    let mut changed = false;
    for record in &records {
        let links = store.links()?;
        let old = links.iter().find(|link| link.key == record.key);
        let link = |local: Option<i64>, mark: String| Link {
            kind: record.kind.name().into(),
            key: record.key.clone(),
            local,
            mark,
            project: record.project.clone(),
        };
        // Kaydın projesi: her projede geçerliyse `Some(None)`, bu cihazda yoksa `None`.
        let place = if record.project.is_empty() {
            Some(None)
        } else {
            links
                .iter()
                .find(|link| link.key == record.project)
                .and_then(|link| link.local)
                .map(Some)
        };
        match record.kind {
            Kind::Settings => {
                let mine = print(&settings(store)?);
                let edited = old.is_some_and(|old| old.mark != mine);
                if record.gone || edited || print(&record.data) == mine {
                    continue;
                }
                apply_settings(store, &record.data)?;
                store.link(&link(Some(0), print(&settings(store)?)))?;
                changed = true;
            }
            Kind::Project => {
                if old.is_some() || record.gone {
                    continue;
                }
                let data: Value = serde_json::from_str(&record.data)?;
                let name = data["name"].as_str().unwrap_or("").trim().to_owned();
                if name.is_empty() {
                    continue;
                }
                let taken = |id: i64| {
                    links
                        .iter()
                        .any(|link| link.kind == Kind::Project.name() && link.local == Some(id))
                };
                let same = store.projects()?.into_iter().find(|project| {
                    project.name.to_lowercase() == name.to_lowercase() && !taken(project.id)
                });
                // Klasör yolu cihazdan cihaza değişir, sahibi burada yeniden seçer.
                let (id, name) = match same {
                    Some(project) => (project.id, project.name),
                    None => (store.create_quietly(&name)?, name),
                };
                store.link(&link(Some(id), name))?;
            }
            Kind::Fact => {
                let facts = store.all_facts()?;
                let mine = old.and_then(|old| old.local);
                let mine = facts.iter().find(|(_, fact)| Some(fact.id) == mine);
                let newer = mine.is_none_or(|(_, fact)| record.touched > fact.touched);
                if record.gone {
                    if let Some((_, fact)) = mine.filter(|_| newer) {
                        store.forget(fact.id)?;
                    }
                    if newer {
                        store.link(&link(None, String::new()))?;
                    }
                    continue;
                }
                let Some(project) = place else {
                    store.link(&link(None, String::new()))?;
                    continue;
                };
                // Burada silinmiş ama silindiği henüz gönderilmemiş bilgi geri gelmez.
                if !newer || old.is_some() && mine.is_none() {
                    continue;
                }
                let data: Value = serde_json::from_str(&record.data)?;
                let text = |name: &str| data[name].as_str().unwrap_or("").to_owned();
                let same = facts.iter().find(|(place, fact)| {
                    *place == project
                        && fact.text.to_lowercase() == text("text").to_lowercase()
                        && !links
                            .iter()
                            .any(|link| link.kind == "fact" && link.local == Some(fact.id))
                });
                let fact = crate::model::Fact {
                    id: mine.or(same).map_or(0, |(_, fact)| fact.id),
                    everywhere: project.is_none(),
                    text: text("text"),
                    detail: text("detail"),
                    source: text("source"),
                    touched: record.touched,
                };
                if fact.text.trim().is_empty() {
                    continue;
                }
                let id = store.put_fact(project, &fact)?;
                store.link(&link(Some(id), record.touched.to_string()))?;
            }
            Kind::Chat => {
                if !chats {
                    continue;
                }
                let times = store.chat_times()?;
                let mine = old.and_then(|old| old.local);
                let mine = times.iter().find(|(id, ..)| Some(*id) == mine);
                let edited =
                    mine.is_some_and(|(_, _, touched)| old.unwrap().mark != touched.to_string());
                if record.gone {
                    // Burada sürdürülen sohbet başka cihazda silindi diye kaybolmaz.
                    if let Some((id, ..)) = mine.filter(|_| !edited) {
                        store.delete_chat(*id)?;
                    }
                    if !edited {
                        store.link(&link(None, String::new()))?;
                    }
                    continue;
                }
                let Some(Some(project)) = place else {
                    store.link(&link(None, String::new()))?;
                    continue;
                };
                if old.is_some() && mine.is_none()
                    || mine.is_some_and(|(_, _, touched)| record.touched <= *touched && !edited)
                {
                    continue;
                }
                let remote: Chat = serde_json::from_str(&record.data)?;
                let Some((id, ..)) = mine else {
                    let id = store.put_chat(project, &remote, record.touched)?;
                    store.link(&link(Some(id), record.touched.to_string()))?;
                    continue;
                };
                let local = store.chat(*id)?;
                match merge(&local, remote.clone(), edited) {
                    // Yereldeki daha ileride, bir sonraki gönderimde gider.
                    Some(chat) if edited && chat.entries.len() == local.entries.len() => {}
                    Some(chat) => {
                        store.put_chat(project, &chat, record.touched)?;
                        store.link(&link(Some(*id), record.touched.to_string()))?;
                    }
                    None => {
                        let copy = Chat {
                            id: 0,
                            title: format!("{} (öteki kopya)", local.title),
                            ..local
                        };
                        store.put_chat(project, &copy, crate::memory::now())?;
                        let chat = Chat { id: *id, ..remote };
                        store.put_chat(project, &chat, record.touched)?;
                        store.link(&link(Some(*id), record.touched.to_string()))?;
                    }
                }
            }
        }
    }
    Ok(changed)
}

// Oturum anahtarının saklanması

/// Yenileme anahtarı Windows'ta yalnızca bu kullanıcının açabileceği biçimde şifrelenir.
pub fn seal(account: &Account) -> Result<String> {
    let text = serde_json::to_string(account)?;
    let data = protect(text.as_bytes(), true)?;
    Ok(data.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn open(sealed: &str) -> Result<Account> {
    let data: std::result::Result<Vec<u8>, _> = (0..sealed.len() / 2)
        .map(|at| u8::from_str_radix(sealed.get(at * 2..at * 2 + 2).unwrap_or(""), 16))
        .collect();
    Ok(serde_json::from_slice(&protect(&data?, false)?)?)
}
#[cfg(windows)]
fn protect(data: &[u8], close: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(data.len())?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // Girdi yalnızca okunur. Çıktı belleğini sistem ayırır, kopyalandıktan sonra bırakılır.
    let good = unsafe {
        if close {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if good == 0 {
        return Err("Oturum bilgisi bu bilgisayarda açılamadı".into());
    }
    let result =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData.cast()) };
    Ok(result)
}
/// Öteki sistemlerde veri klasörünün kendi erişim izni korur.
#[cfg(not(windows))]
fn protect(data: &[u8], _close: bool) -> Result<Vec<u8>> {
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chat::Who, model::Fact};
    use std::path::Path;

    /// The names are those of web/src/aimece-session.ts, which writes the file.
    #[test]
    fn reads_the_account_reminote_hands_over() {
        let text =
            r#"{"v":1,"uid":"u","email":null,"refreshToken":"r","apiKey":"k","projectId":"p"}"#;
        let session: SharedSession = serde_json::from_str(text).unwrap();
        assert_eq!(
            [
                session.uid,
                session.refresh_token,
                session.api_key,
                session.project_id
            ],
            ["u", "r", "k", "p"]
        );
    }

    /// Bulutun yerine geçen liste. Aynı anahtarın son hâli kalır.
    #[derive(Default)]
    struct Cloud(Vec<(usize, Record)>, usize);
    impl Cloud {
        fn sync(&mut self, store: &mut Memory, seen: &mut usize) {
            let new = |seen: usize, list: &[(usize, Record)]| {
                let list = list.iter().filter(|(at, _)| *at > seen);
                list.map(|(_, record)| record.clone()).collect::<Vec<_>>()
            };
            if revive(store).unwrap() {
                *seen = 0;
            }
            incoming(store, new(*seen, &self.0), true).unwrap();
            *seen = self.1;
            let items = outgoing(store, true).unwrap();
            for item in &items {
                self.1 += 1;
                self.0.retain(|(_, old)| old.key != item.record.key);
                self.0.push((self.1, item.record.clone()));
            }
            sent(store, &items).unwrap();
        }
    }
    fn device() -> Memory {
        Memory::open(Path::new(":memory:")).unwrap()
    }
    fn texts(store: &Memory) -> Vec<String> {
        let mut list: Vec<_> = store.all_facts().unwrap();
        list.sort_by(|a, b| a.1.text.cmp(&b.1.text));
        list.into_iter().map(|(_, fact)| fact.text).collect()
    }
    fn fact(id: i64, text: &str, touched: i64) -> Fact {
        Fact {
            id,
            text: text.into(),
            source: "Sahip".into(),
            touched,
            ..Fact::default()
        }
    }
    fn chat(words: &[&str]) -> Chat {
        let entries = words.iter().enumerate().map(|(i, text)| Entry {
            detail: format!("yerel ayrıntı {i}"),
            ..Entry::new(if i % 2 == 0 { Who::Owner } else { Who::Agent }, *text)
        });
        Chat {
            title: "Sohbet".into(),
            entries: entries.collect(),
            ..Chat::default()
        }
    }

    #[test]
    fn two_devices_share_memory_settings_and_projects() {
        let (mut home, mut work, mut cloud) = (device(), device(), Cloud::default());
        let (mut a, mut b) = (0, 0);
        let project = home.create("Reminote", "D:\\dev\\reminote").unwrap();
        home.put_fact(Some(project), &fact(0, "Sunucu 8787'de", 10))
            .unwrap();
        home.put_fact(None, &fact(0, "Emoji yok", 11)).unwrap();
        let mut company = home.company().unwrap();
        company.owner = "Ev".into();
        company.full_access = true;
        company.servers.insert("x".into(), "gizli komut".into());
        home.save_company(&company).unwrap();
        cloud.sync(&mut home, &mut a);
        let sent = format!("{:?}", cloud.0);
        assert!(!sent.contains("gizli komut") && !sent.contains("dev\\\\reminote"));

        // Öteki cihazda aynı adlı proje zaten var, ikincisi açılmaz.
        let own = work.create("reminote", "E:\\is").unwrap();
        cloud.sync(&mut work, &mut b);
        assert_eq!(texts(&work), ["Emoji yok", "Sunucu 8787'de"]);
        assert_eq!(work.projects().unwrap().len(), 2);
        assert_eq!(work.facts(own).unwrap().len(), 2);
        let got = work.company().unwrap();
        assert_eq!(got.owner, "Ev");
        assert!(
            !got.full_access && got.servers.is_empty(),
            "izinler taşınmaz"
        );

        // Değişiklik olmayınca hiçbir şey gönderilmez.
        assert!(outgoing(&mut work, true).unwrap().is_empty());
        cloud.sync(&mut home, &mut a);
        assert!(outgoing(&mut home, true).unwrap().is_empty());

        // Düzeltme ve silme iki yönde de geçer.
        let id = |store: &Memory, text: &str| {
            let list = store.all_facts().unwrap();
            list.into_iter().find(|(_, f)| f.text == text).unwrap().1.id
        };
        let port = id(&work, "Sunucu 8787'de");
        work.put_fact(Some(own), &fact(port, "Sunucu 9000'de", 20))
            .unwrap();
        cloud.sync(&mut work, &mut b);
        home.forget(id(&home, "Emoji yok")).unwrap();
        cloud.sync(&mut home, &mut a);
        cloud.sync(&mut work, &mut b);
        assert_eq!(texts(&home), ["Sunucu 9000'de"]);
        assert_eq!(texts(&work), ["Sunucu 9000'de"]);

        // Projeyi bir cihazdan kaldırmak ötekinden silmez, yeniden ekleyince kayıtları gelir.
        work.remove(own).unwrap();
        cloud.sync(&mut work, &mut b);
        cloud.sync(&mut home, &mut a);
        assert_eq!(texts(&home), ["Sunucu 9000'de"]);
        assert!(texts(&work).is_empty());
        work.create("Reminote", "E:\\yeni").unwrap();
        cloud.sync(&mut work, &mut b);
        assert_eq!(texts(&work), ["Sunucu 9000'de"]);
        cloud.sync(&mut home, &mut a);
        assert_eq!(home.projects().unwrap().len(), 2);
    }

    #[test]
    fn a_new_project_never_inherits_the_records_of_a_removed_one() {
        let (mut home, mut work, mut cloud) = (device(), device(), Cloud::default());
        let (mut a, mut b) = (0, 0);
        let old = home.create("Tez", "").unwrap();
        home.put_fact(Some(old), &fact(0, "tez notu", 10)).unwrap();
        cloud.sync(&mut home, &mut a);
        home.remove(old).unwrap();
        assert_eq!(
            home.create("Araç", "").unwrap(),
            old,
            "numara yeniden kullanılır"
        );
        cloud.sync(&mut home, &mut a);
        // Önceki sürümün karıştırdığı bağlantı da ayrılır.
        let place = home.create("Eski", "").unwrap();
        cloud.sync(&mut home, &mut a);
        let links = home.links().unwrap();
        let link = links
            .iter()
            .find(|link| link.local == Some(place) && link.kind == "project");
        let mixed = Link {
            mark: "Kaldırılan".into(),
            ..link.unwrap().clone()
        };
        home.link(&mixed).unwrap();
        cloud.sync(&mut home, &mut a);
        assert!(texts(&home).is_empty());

        cloud.sync(&mut work, &mut b);
        let mut names: Vec<String> = work
            .projects()
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        names.sort();
        assert_eq!(names, ["Araç", "Eski", "Kaldırılan", "Tez", "Yerel Stüdyo"]);
        for project in work.projects().unwrap() {
            let count = work.facts(project.id).unwrap().len();
            assert_eq!(
                count,
                usize::from(project.name == "Tez"),
                "{}",
                project.name
            );
        }
    }

    #[test]
    fn chats_continue_on_the_other_device_without_losing_local_details() {
        let (mut home, mut work, mut cloud) = (device(), device(), Cloud::default());
        let (mut a, mut b) = (0, 0);
        let project = home.projects().unwrap()[0].id;
        let secret = format!("anahtar ghp_{}", "a1".repeat(18));
        let id = home
            .put_chat(project, &chat(&["merhaba", "selam", &secret]), 10)
            .unwrap();
        cloud.sync(&mut home, &mut a);
        let sent = format!("{:?}", cloud.0);
        assert!(!sent.contains("ghp_") && !sent.contains("yerel ayrıntı"));
        cloud.sync(&mut work, &mut b);
        let (there, place, _) = work.chat_times().unwrap()[0];
        let mut talk = work.chat(there).unwrap();
        assert_eq!(talk.entries[2].text, "[gizli satır]");
        talk.entries.push(Entry::new(Who::Agent, "iş yerinden"));
        work.put_chat(place, &talk, 20).unwrap();
        cloud.sync(&mut work, &mut b);
        cloud.sync(&mut home, &mut a);
        let talk = home.chat(id).unwrap();
        assert_eq!(talk.entries.len(), 4);
        assert_eq!(talk.entries[0].detail, "yerel ayrıntı 0");
        assert_eq!(talk.entries[2].text, secret, "yereldeki özgün metin kalır");

        // İkisi de ayrı sürdürürse iki konuşma da durur.
        for (store, id, place, word, time) in [
            (&mut home, id, project, "evden", 30),
            (&mut work, there, place, "işten", 31),
        ] {
            let mut talk = store.chat(id).unwrap();
            talk.entries.push(Entry::new(Who::Owner, word));
            store.put_chat(place, &talk, time).unwrap();
        }
        cloud.sync(&mut home, &mut a);
        cloud.sync(&mut work, &mut b);
        cloud.sync(&mut home, &mut a);
        for store in [&home, &work] {
            let times = store.chat_times().unwrap();
            let ends: Vec<String> = times
                .iter()
                .map(|(id, ..)| {
                    store
                        .chat(*id)
                        .unwrap()
                        .entries
                        .last()
                        .unwrap()
                        .text
                        .clone()
                })
                .collect();
            assert_eq!(ends.len(), 2, "{ends:?}");
            assert!(ends.contains(&"evden".into()) && ends.contains(&"işten".into()));
        }
    }

    #[test]
    fn the_sign_in_is_not_stored_as_plain_text() {
        let account = Account {
            uid: "u".into(),
            email: "a@example.com".into(),
            refresh: "yenileme-anahtari".into(),
        };
        let sealed = seal(&account).unwrap();
        assert!(!sealed.contains("yenileme"));
        assert_eq!(open(&sealed).unwrap(), account);
        assert!(open("00ff").is_err());
    }

    /// Firebase öykünücüsüyle uçtan uca: AIMECE_EMULATOR=1.
    #[tokio::test]
    #[ignore = "needs the firebase emulator"]
    async fn live_accounts_sync_and_stay_apart() -> Result<()> {
        assert!(
            std::env::var_os("AIMECE_EMULATOR").is_some(),
            "yalnızca öykünücüde"
        );
        let mail = format!("{}@example.com", new_key());
        let first = sign_in(&mail, "deneme-parola", true).await?;
        assert!(sign_in(&mail, "yanlis-parola", false).await.is_err());
        assert!(sign_in(&mail, "deneme-parola", true).await.is_err());
        let (mut home, mut work) = (device(), device());
        let project = home.projects()?[0].id;
        for n in 0..45 {
            home.put_fact(Some(project), &fact(0, &format!("bilgi {n:02}"), n))?;
        }
        home.put_chat(project, &chat(&["merhaba", "selam"]), 5)?;
        let step = async |store: &mut Memory, account: &Account, cursor: &mut String| {
            let pull = pull(account.clone(), cursor.clone()).await?;
            incoming(store, pull.records, true)?;
            *cursor = pull.cursor;
            let items = outgoing(store, true)?;
            let records: Vec<Record> = items.iter().map(|item| item.record.clone()).collect();
            push(&account.uid, &pull.token, &records).await?;
            sent(store, &items)?;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>(items.len())
        };
        let (mut a, mut b) = (String::new(), String::new());
        assert!(step(&mut home, &first, &mut a).await? > 45);
        let again = sign_in(&mail, "deneme-parola", false).await?;
        step(&mut work, &again, &mut b).await?;
        assert_eq!(texts(&work).len(), 45);
        assert_eq!(work.chat_times()?.len(), 1);
        assert_eq!(step(&mut work, &again, &mut b).await?, 0);
        // Başka hesap bu kayıtları ne okuyabilir ne yazabilir.
        let other = sign_in(&format!("{}@example.com", new_key()), "deneme-parola", true).await?;
        let mut spy = Account {
            uid: first.uid.clone(),
            ..other.clone()
        };
        assert!(pull(spy.clone(), String::new()).await.is_err());
        let token = access(&mut spy).await?;
        let record = Record {
            key: "settings".into(),
            kind: Kind::Settings,
            project: String::new(),
            data: "{}".into(),
            touched: 1,
            gone: false,
        };
        assert!(
            push(&first.uid, &token, std::slice::from_ref(&record))
                .await
                .is_err()
        );
        push(&other.uid, &token, &[record]).await?;
        Ok(())
    }
}
