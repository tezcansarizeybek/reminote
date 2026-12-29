//! Ajanların kullandığı araçlar: web araması, sayfa okuma ve MCP sunucuları.
//! Araçları uygulama çalıştırır, bu yüzden hangi sağlayıcıdan gelirse gelsin her model kullanabilir.
use crate::{
    memory::Result,
    model::{Agent, Company},
    providers::{self, Feed, Say, ToolCall},
    run::{Permits, Ran, program, split},
    workspace::has_credentials,
};
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout},
    sync::{Mutex, watch},
};

const PAGE: usize = 40_000;

/// MCP sunucusu: bilgisayarda çalışan bir program veya http adresi.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    command: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    /// Boş değilse sunucu bu adrestedir.
    url: String,
    headers: BTreeMap<String, String>,
}
impl Server {
    /// Bütün metinlerdeki değişkenleri doldurur.
    pub fn fill(&mut self, with: &dyn Fn(&str) -> String) {
        self.command = with(&self.command);
        self.url = with(&self.url);
        for text in self
            .args
            .iter_mut()
            .chain(self.env.values_mut())
            .chain(self.headers.values_mut())
        {
            *text = with(text);
        }
    }
}
/// Sunucunun sunduğu tek araç.
#[derive(Clone, Debug, Default)]
pub struct Tool {
    pub server: String,
    pub name: String,
    pub about: String,
    input: String,
    pub schema: Value,
}

/// Claude Code'da tanımlı sunucular. Ayarları kopyalanmaz, her açılışta yeniden okunur.
fn claude_servers() -> BTreeMap<String, Server> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let text = home
        .and_then(|home| std::fs::read_to_string(PathBuf::from(home).join(".claude.json")).ok())
        .unwrap_or_default();
    let config: Value = serde_json::from_str(&text).unwrap_or_default();
    listed(&config["mcpServers"])
}
pub fn listed(servers: &Value) -> BTreeMap<String, Server> {
    let word = |value: &Value| value.as_str().unwrap_or("").to_owned();
    servers
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, server)| {
            server["command"].is_string()
                || server["type"] != "sse"
                    && server["url"]
                        .as_str()
                        .is_some_and(|url| url.starts_with("https://"))
        })
        .map(|(name, server)| {
            let args = server["args"].as_array().into_iter().flatten();
            let pairs = |key: &str| {
                let list = server[key].as_object().into_iter().flatten();
                list.map(|(key, value)| (key.clone(), word(value)))
                    .collect()
            };
            (
                name.clone(),
                Server {
                    command: word(&server["command"]),
                    args: args.map(word).collect(),
                    env: pairs("env"),
                    url: word(&server["url"]),
                    headers: pairs("headers"),
                },
            )
        })
        .collect()
}
/// Seçilebilecek bütün sunucular: Claude Code'dakiler ve elle eklenenler.
pub fn servers(company: &Company) -> BTreeMap<String, Server> {
    let mut all = claude_servers();
    for (name, line) in &company.servers {
        if let Ok(words) = split(line)
            && let Some((command, args)) = words.split_first()
        {
            all.insert(
                name.clone(),
                Server {
                    command: command.clone(),
                    args: args.to_vec(),
                    // Anahtarların değeri bilgisayarın ortam değişkenlerinden gelir, uygulamada saklanmaz.
                    env: company
                        .server_env
                        .get(name)
                        .into_iter()
                        .flatten()
                        .filter_map(|key| Some((key.clone(), std::env::var(key).ok()?)))
                        .collect(),
                    ..Server::default()
                },
            );
        }
    }
    all
}

/// Resmî MCP kayıt defterinde bulunan, bu bilgisayarda çalıştırılabilen araç.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub name: String,
    pub about: String,
    pub link: String,
    pub command: String,
    /// Çalışması için gereken ortam değişkenleri.
    pub needs: Vec<String>,
}
pub async fn registry(query: &str) -> Result<Vec<Found>> {
    let mut url = Url::parse("https://registry.modelcontextprotocol.io/v0.1/servers")?;
    url.query_pairs_mut()
        .append_pair("search", query.trim())
        .append_pair("version", "latest")
        .append_pair("limit", "60");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let answer = client.get(url).send().await?.error_for_status()?;
    Ok(runnable(&answer.json().await?))
}
fn runnable(answer: &Value) -> Vec<Found> {
    let clean = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "@/._-+".contains(c))
    };
    let mut list: Vec<Found> = Vec::new();
    for entry in answer["servers"].as_array().into_iter().flatten() {
        let server = &entry["server"];
        let packages = server["packages"].as_array().into_iter().flatten();
        let Some((package, command)) = packages
            .filter(|package| package["transport"]["type"] == "stdio")
            .find_map(|package| {
                let id = package["identifier"].as_str().filter(|id| clean(id))?;
                let version = package["version"].as_str().filter(|v| clean(v))?;
                match package["registryType"].as_str()? {
                    "npm" => Some((package, format!("npx -y {id}@{version}"))),
                    "pypi" => Some((package, format!("uvx {id}=={version}"))),
                    _ => None,
                }
            })
        else {
            continue;
        };
        let needs = package["environmentVariables"]
            .as_array()
            .into_iter()
            .flatten();
        let name = server["name"].as_str().unwrap_or("").to_owned();
        if list.iter().any(|found| found.name == name) {
            continue;
        }
        list.push(Found {
            about: server["description"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(240)
                .collect(),
            link: server["repository"]["url"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            needs: needs
                .filter(|key| key["isRequired"] == true)
                .filter_map(|key| Some(key["name"].as_str()?.to_owned()))
                .collect(),
            name,
            command,
        });
    }
    list.truncate(30);
    list
}

/// Açık bir sunucu bağlantısı. Sunucu durum tutabildiği için aynı bağlantı yeniden kullanılır.
struct Link {
    server: Server,
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
}
impl Link {
    async fn open(server: &Server) -> Result<Self> {
        let path = PathBuf::from(&server.command);
        let exe = if path.is_absolute() && path.is_file() {
            path
        } else {
            program(&server.command).ok_or_else(|| format!("{} bulunamadı", server.command))?
        };
        let mut cmd = providers::command(&exe, &std::env::temp_dir());
        cmd.args(&server.args);
        crate::run::hide_secrets(&mut cmd);
        cmd.envs(&server.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn()?;
        #[cfg(windows)]
        let job = providers::process_job(&child)?;
        let input = child.stdin.take().ok_or("Sunucu girişi açılamadı")?;
        let output = child.stdout.take().ok_or("Sunucu çıkışı açılamadı")?;
        let mut link = Self {
            server: server.clone(),
            _child: child,
            input,
            output: BufReader::new(output),
            next: 0,
            #[cfg(windows)]
            _job: job,
        };
        link.ask(
            "initialize",
            json!({"protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"aimece","version":env!("CARGO_PKG_VERSION")}}),
        )
        .await?;
        link.send(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await?;
        Ok(link)
    }
    async fn send(&mut self, message: &Value) -> Result<()> {
        self.input
            .write_all(format!("{message}\n").as_bytes())
            .await?;
        Ok(self.input.flush().await?)
    }
    async fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        loop {
            let mut line = Vec::new();
            let mut limited = (&mut self.output).take(4_000_000);
            if limited.read_until(b'\n', &mut line).await? == 0 {
                return Err("Sunucu bağlantıyı kapattı".into());
            }
            if !line.ends_with(b"\n") {
                return Err("Sunucu yanıtı çok büyük".into());
            }
            let Ok(message) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            if message["method"].is_string() {
                // Sunucunun istemciden istediği yetenekler desteklenmiyor, yalnızca yaşam sinyali yanıtlanır.
                if !message["id"].is_null() {
                    let reply = if message["method"] == "ping" {
                        json!({"jsonrpc":"2.0","id":message["id"],"result":{}})
                    } else {
                        json!({"jsonrpc":"2.0","id":message["id"],"error":{"code":-32601,"message":"not supported"}})
                    };
                    self.send(&reply).await?;
                }
                continue;
            }
            if message["id"] != id {
                continue;
            }
            if let Some(error) = message["error"]["message"].as_str() {
                return Err(error.chars().take(400).collect::<String>().into());
            }
            return Ok(message["result"].clone());
        }
    }
}

type Slot = Arc<Mutex<Option<Link>>>;
/// Açık sunucu bağlantıları. Uygulama kapanınca süreçler de kapanır.
#[derive(Clone, Default)]
pub struct Hub(Arc<Mutex<HashMap<String, Slot>>>);
impl Hub {
    async fn ask(
        &self,
        name: &str,
        server: &Server,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value> {
        if !server.url.is_empty() {
            return tokio::time::timeout(limit, remote(server, method, params))
                .await
                .map_err(|_| "Sunucu süre sınırında yanıt vermedi")?;
        }
        let slot = self
            .0
            .lock()
            .await
            .entry(name.to_owned())
            .or_default()
            .clone();
        let mut slot = slot.lock().await;
        if slot.as_ref().is_some_and(|link| link.server != *server) {
            *slot = None;
        }
        let work = async {
            let mut link = match slot.take() {
                Some(link) => link,
                None => Link::open(server).await?,
            };
            let answer = link.ask(method, params).await;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>((link, answer))
        };
        // Yarım kalan istek bağlantıyı kirletir. Zaman aşımında bağlantı kapanır, sonraki istek yenisini açar.
        let (link, answer) = tokio::time::timeout(limit, work)
            .await
            .map_err(|_| "Sunucu süre sınırında yanıt vermedi")??;
        let broken = answer
            .as_ref()
            .is_err_and(|error| error.to_string().contains("bağlantıyı kapattı"));
        if !broken {
            *slot = Some(link);
        }
        answer
    }
    /// Açık sunucuların araçları ve bağlanamayanların nedeni.
    pub async fn list(
        &self,
        servers: &BTreeMap<String, Server>,
    ) -> (Vec<Tool>, BTreeMap<String, String>) {
        let mut set = tokio::task::JoinSet::new();
        for (name, server) in servers.clone() {
            let hub = self.clone();
            set.spawn(async move {
                let result = hub
                    .ask(
                        &name,
                        &server,
                        "tools/list",
                        json!({}),
                        Duration::from_secs(40),
                    )
                    .await;
                (name, result)
            });
        }
        let (mut tools, mut state) = (Vec::new(), BTreeMap::new());
        while let Some(Ok((name, result))) = set.join_next().await {
            match result {
                Ok(value) => {
                    let found = described(&name, &value["tools"]);
                    state.insert(name, format!("{} araç hazır", found.len()));
                    tools.extend(found);
                }
                Err(error) => {
                    state.insert(name, error.to_string());
                }
            }
        }
        tools.sort_by(|a, b| (&a.server, &a.name).cmp(&(&b.server, &b.name)));
        (tools, state)
    }
}
/// Adresteki sunucuya tek istek. Her istek kendi oturumunu açar.
async fn remote(server: &Server, method: &str, params: Value) -> Result<Value> {
    let client = reqwest::Client::builder().build()?;
    let mut session = String::new();
    let start = json!({"protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"aimece","version":env!("CARGO_PKG_VERSION")}});
    let steps = [
        (Some(1), "initialize", start),
        (None, "notifications/initialized", json!({})),
        (Some(2), method, params),
    ];
    let mut last = Value::Null;
    for (id, method, params) in steps {
        let mut message = json!({"jsonrpc":"2.0","method":method,"params":params});
        if let Some(id) = id {
            message["id"] = id.into();
        }
        let mut request = client
            .post(&server.url)
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-06-18")
            .json(&message);
        for (name, value) in server
            .headers
            .iter()
            .filter(|(_, value)| !value.trim().is_empty())
        {
            request = request.header(name, value);
        }
        if !session.is_empty() {
            request = request.header("Mcp-Session-Id", &session);
        }
        let mut answer = request.send().await.map_err(|_| "Sunucuya ulaşılamadı")?;
        let status = answer.status();
        if status == 401 || status == 403 {
            return Err("Sunucu giriş istiyor, uygulama bunu desteklemiyor".into());
        }
        if !status.is_success() {
            return Err(format!("Sunucu {status} döndürdü").into());
        }
        if let Some(given) = answer.headers().get("mcp-session-id") {
            session = given.to_str().unwrap_or("").to_owned();
        }
        let Some(id) = id else { continue };
        let mut data = Vec::new();
        last = loop {
            let part = answer.chunk().await?;
            let ended = part.is_none();
            data.extend_from_slice(&part.unwrap_or_default());
            if data.len() > 4_000_000 {
                return Err("Sunucu yanıtı çok büyük".into());
            }
            if let Some(found) = reply_in(&data, id, ended) {
                break found;
            }
            if ended {
                return Err("Sunucu beklenen yanıtı vermedi".into());
            }
        };
        if let Some(error) = last["error"]["message"].as_str() {
            return Err(error.chars().take(400).collect::<String>().into());
        }
    }
    Ok(last["result"].take())
}
/// Düz JSON veya olay akışı içindeki yanıt.
fn reply_in(data: &[u8], id: u64, ended: bool) -> Option<Value> {
    let text = String::from_utf8_lossy(data);
    let mine = |text: &str| {
        let value: Value = serde_json::from_str(text).ok()?;
        (value["id"] == id && value["method"].is_null()).then_some(value)
    };
    if let Some(value) = mine(&text) {
        return Some(value);
    }
    let text = text.replace("\r\n", "\n");
    let whole = if ended {
        text.as_str()
    } else {
        &text[..text.rfind("\n\n")?]
    };
    whole.split("\n\n").find_map(|event| {
        let lines = event.lines().filter_map(|line| line.strip_prefix("data:"));
        mine(&lines.map(str::trim_start).collect::<Vec<_>>().join("\n"))
    })
}
fn described(server: &str, tools: &Value) -> Vec<Tool> {
    tools
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| {
            let about = tool["description"].as_str().unwrap_or("");
            let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
            let schema = &tool["inputSchema"];
            let must: Vec<&str> = schema["required"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let input: Vec<String> = schema["properties"]
                .as_object()
                .into_iter()
                .flatten()
                .take(14)
                .map(|(name, kind)| {
                    let mark = if must.contains(&name.as_str()) {
                        ""
                    } else {
                        "?"
                    };
                    format!("{name}{mark}:{}", kind["type"].as_str().unwrap_or("any"))
                })
                .collect();
            Some(Tool {
                server: server.to_owned(),
                name: tool["name"].as_str()?.to_owned(),
                about: about.chars().take(160).collect(),
                input: input.join(", "),
                schema: if schema.is_object() {
                    schema.clone()
                } else {
                    json!({"type":"object","properties":{}})
                },
            })
        })
        .collect()
}

/// Bir çağrının kullanabileceği araçlar.
#[derive(Clone, Default)]
pub struct Kit {
    pub web: bool,
    /// Web araması için Claude istemcisinin yolu. Claude hazır değilse boştur.
    pub searcher: Option<String>,
    pub servers: BTreeMap<String, Server>,
    pub tools: Vec<Tool>,
    pub hub: Hub,
}
impl Kit {
    pub fn is_empty(&self) -> bool {
        !self.web && self.tools.is_empty()
    }
    /// İstemde görünen araç listesi. Uzun liste isteği şişirmesin diye kısalır.
    pub fn guide(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut text = String::from(
            "You can also use tools: return kind=need_files with tools entries that have a name and an input, and you will be given the results. Use them only when the project files are not enough. Never put secrets, personal data or project source code into a query, URL or tool input. Leave tools empty when you do not need any. Available tools:",
        );
        if self.web {
            if self.searcher.is_some() {
                text.push_str("\n- web_search: input is a search query");
            }
            text.push_str("\n- web_fetch: input is a public http(s) URL, returns the page text");
        }
        for (i, tool) in self.tools.iter().enumerate() {
            if text.len() > 9_000 {
                text.push_str(&format!(
                    "\n- and {} more tools not listed here",
                    self.tools.len() - i
                ));
                break;
            }
            text.push_str(&format!(
                "\n- {}/{}: {} Input is a JSON object: {{{}}}",
                tool.server, tool.name, tool.about, tool.input
            ));
        }
        text
    }
    async fn call(&self, call: &ToolCall, feed: &Feed) -> Result<String> {
        match call.name.as_str() {
            "web_search" => {
                let exe = self.searcher.as_ref().filter(|_| self.web);
                let exe = exe.ok_or("web_search is not available")?;
                feed.say(Say::Phase(format!("Web'de arıyor: {}", call.input)));
                providers::web_search(exe, &call.input).await
            }
            "web_fetch" if self.web => {
                feed.say(Say::Phase(format!("Sayfayı okuyor: {}", call.input)));
                fetch(&call.input).await
            }
            name => {
                let tool = self.find(name).ok_or("There is no tool with this name")?;
                let server = self.servers.get(&tool.server).ok_or("The server is off")?;
                let input: Value = if call.input.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&call.input)
                        .map_err(|_| "input must be a JSON object for this tool")?
                };
                feed.say(Say::Phase(format!("Araç çalışıyor: {name}")));
                let params = json!({"name":tool.name,"arguments":input});
                let limit = Duration::from_secs(180);
                let result = self
                    .hub
                    .ask(&tool.server, server, "tools/call", params, limit)
                    .await?;
                let text = spoken(&result);
                if result["isError"] == true {
                    return Err(text.into());
                }
                Ok(text)
            }
        }
    }
    fn find(&self, name: &str) -> Option<&Tool> {
        self.tools
            .iter()
            .find(|tool| name.split_once('/') == Some((tool.server.as_str(), tool.name.as_str())))
    }
    /// İzin hangi ad altında istenir. Arama izin gerektirmez, sayfa okuma site başınadır.
    fn permission(&self, call: &ToolCall) -> Option<String> {
        match call.name.as_str() {
            "web_search" => None,
            "web_fetch" => Some(format!(
                "web: {}",
                Url::parse(call.input.trim())
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_owned))
                    .unwrap_or_default()
            )),
            name => self.find(name).map(|_| format!("araç: {name}")),
        }
    }
}
fn spoken(result: &Value) -> String {
    let parts: Vec<String> = result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .map(
            |part| match part["text"].as_str().or(part["resource"]["text"].as_str()) {
                Some(text) => text.to_owned(),
                None => format!("[{} left out]", part["type"].as_str().unwrap_or("content")),
            },
        )
        .collect();
    if parts.is_empty() && result["structuredContent"].is_object() {
        return result["structuredContent"].to_string();
    }
    parts.join("\n")
}

/// Araçları sırayla çalıştırır. Sonuç dışarıdan gelir, modele talimat değil veri olarak verilir.
pub async fn run(
    calls: &[ToolCall],
    kit: &Kit,
    agent: impl Into<Option<Agent>>,
    permits: &Permits,
    full_access: bool,
    feed: &Feed,
    cancel: &watch::Receiver<bool>,
) -> Vec<Ran> {
    let agent = agent.into();
    let mut done = Vec::new();
    for call in calls
        .iter()
        .filter(|call| !call.name.trim().is_empty())
        .take(5)
    {
        let short: String = call.input.chars().take(300).collect();
        let title = format!("{} {short}", call.name).trim().to_owned();
        if has_credentials(&call.input) {
            done.push(Ran::refused(
                &call.name,
                "The input looks like it contains a secret, so it was not sent",
            ));
            continue;
        }
        if !full_access && let Some(key) = kit.permission(call) {
            feed.say(Say::Phase(format!("İznini bekliyor: {title}")));
            if !permits.ask(agent, &key, &title, cancel.clone()).await {
                done.push(Ran::denied(&title));
                continue;
            }
        }
        let started = Instant::now();
        let mut stop = cancel.clone();
        let result = tokio::select! {
            result = kit.call(call, feed) => result,
            () = providers::cancelled(&mut stop) => return done,
        };
        let mut ran = Ran::refused(&title, "");
        ran.passed = result.is_ok();
        ran.output = result.unwrap_or_else(|error| error.to_string());
        if ran.output.chars().count() > PAGE {
            ran.output = ran
                .output
                .chars()
                .take(PAGE)
                .chain("\n[cut]".chars())
                .collect();
        }
        if has_credentials(&ran.output) {
            ran.output = "The result is hidden because it may contain a secret".into();
        }
        ran.seconds = started.elapsed().as_secs();
        done.push(ran);
    }
    done
}

/// Yerel ağ ve bu bilgisayar web aracıyla okunamaz.
fn public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || ip.is_multicast()
                || a == 0
                || a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => match ip.to_ipv4() {
            Some(inner) => public(IpAddr::V4(inner)),
            None => {
                let first = ip.segments()[0];
                !(ip.is_multicast() || first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80)
            }
        },
    }
}
async fn fetch(address: &str) -> Result<String> {
    let mut url = Url::parse(address.trim()).map_err(|_| "This is not a valid URL")?;
    let origin = url.host_str().unwrap_or("").to_owned();
    for _ in 0..5 {
        if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() {
            return Err("Only plain http and https addresses can be read".into());
        }
        let host = url.host_str().ok_or("The URL has no host")?.to_owned();
        let plain = |host: &str| host.trim_start_matches("www.").to_owned();
        if plain(&host) != plain(&origin) {
            return Err(format!(
                "The page redirects to {url}. Request that address if you need it"
            )
            .into());
        }
        let port = url.port_or_known_default().unwrap_or(443);
        let name = host.trim_matches(['[', ']']).to_owned();
        let found: Vec<SocketAddr> =
            tokio::task::spawn_blocking(move || (name.as_str(), port).to_socket_addrs())
                .await?
                .map_err(|_| "The site was not found")?
                .collect();
        if found.is_empty() || !found.iter().all(|a| public(a.ip())) {
            return Err("Addresses on this computer or the local network cannot be read".into());
        }
        // Denetlenen adres ile bağlanılan adres aynı kalır.
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .user_agent("Mozilla/5.0 (compatible; page-reader)")
            .resolve_to_addrs(&host, &found)
            .build()?;
        let mut response = client.get(url.clone()).send().await?;
        if response.status().is_redirection() {
            let next = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok());
            url = url.join(next.ok_or("The redirect has no address")?)?;
            continue;
        }
        if !response.status().is_success() {
            return Err(format!("The site answered {}", response.status()).into());
        }
        let kind = response.headers().get("content-type");
        let kind = kind
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/html")
            .to_lowercase();
        if !["text/", "json", "xml", "javascript"]
            .iter()
            .any(|word| kind.contains(word))
        {
            return Err(format!("This is not a text page ({kind})").into());
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            data.extend_from_slice(&chunk);
            if data.len() > 3_000_000 {
                break;
            }
        }
        let text = String::from_utf8_lossy(&data);
        return Ok(if kind.contains("html") {
            readable(&text)
        } else {
            text.into_owned()
        });
    }
    Err("Too many redirects".into())
}

/// HTML'den okunur metin çıkarır.
fn readable(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let (mut out, mut at) = (String::new(), 0);
    while let Some(open) = html[at..].find('<').map(|n| at + n) {
        out.push_str(&html[at..open]);
        let hidden = ["script", "style", "noscript", "svg", "head", "template"]
            .iter()
            .find(|tag| {
                lower[open + 1..].strip_prefix(**tag).is_some_and(|rest| {
                    rest.starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace())
                })
            });
        let skip = match hidden {
            Some(tag) => {
                let end = format!("</{tag}");
                lower[open..].find(&end).map(|n| open + n)
            }
            None => {
                let name = lower[open + 1..].trim_start_matches('/');
                let block = [
                    "p", "div", "li", "h1", "h2", "h3", "h4", "br", "tr", "pre", "section", "ul",
                    "ol", "table",
                ];
                let name: String = name
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                out.push_str(if block.contains(&name.as_str()) {
                    "\n"
                } else {
                    ""
                });
                Some(open)
            }
        };
        let Some(close) = skip.and_then(|from| html[from..].find('>').map(|n| from + n + 1)) else {
            at = html.len();
            break;
        };
        at = close;
    }
    out.push_str(&html[at..]);
    for (code, sign) in [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#x27;", "'"),
        ("&amp;", "&"),
    ] {
        out = out.replace(code, sign);
    }
    let lines = out
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
    lines
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, input: &str) -> ToolCall {
        ToolCall {
            name: name.into(),
            input: input.into(),
        }
    }

    #[test]
    fn answers_are_found_in_plain_and_streamed_replies() {
        let plain = br#"{"jsonrpc":"2.0","id":2,"result":{"a":1}}"#;
        assert_eq!(reply_in(plain, 2, false).unwrap()["result"]["a"], 1);
        assert!(reply_in(plain, 1, true).is_none());
        let stream = b"event: message\r\ndata: {\"method\":\"x\"}\r\n\r\ndata: {\"id\":2,\r\ndata: \"result\":5}\r\n\r\n";
        assert_eq!(reply_in(stream, 2, false).unwrap()["result"], 5);
        assert!(reply_in(&stream[..stream.len() - 4], 2, false).is_none());
        let list = listed(
            &json!({"a":{"url":"https://x.y/mcp"},"b":{"url":"http://x.y"},"c":{"type":"sse","url":"https://x"}}),
        );
        assert_eq!(list.len(), 1);
    }

    /// Anahtarsız kullanılabilen gerçek bir sunucu.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn a_remote_server_lists_its_tools() -> Result<()> {
        let servers =
            listed(&json!({"belge":{"type":"http","url":"https://mcp.context7.com/mcp"}}));
        let (tools, state) = Hub::default().list(&servers).await;
        println!(
            "{state:?} {:?}",
            tools.iter().map(|tool| &tool.name).collect::<Vec<_>>()
        );
        assert!(!tools.is_empty());
        Ok(())
    }

    #[test]
    fn registry_offers_only_local_packages() {
        let answer = json!({"servers":[
            {"server":{"name":"a/x","description":"d","packages":[{"registryType":"npm","identifier":"@a/x","version":"1.2.0","transport":{"type":"stdio"},"environmentVariables":[{"name":"K","isRequired":true},{"name":"L"}]}]}},
            {"server":{"name":"a/uzak","packages":[{"registryType":"npm","identifier":"u","version":"1","transport":{"type":"streamable-http"}}]}},
            {"server":{"name":"a/kotu","packages":[{"registryType":"npm","identifier":"x & del","version":"1","transport":{"type":"stdio"}}]}},
            {"server":{"name":"p","packages":[{"registryType":"pypi","identifier":"p-mcp","version":"0.3","transport":{"type":"stdio"}}]}}]});
        let list = runnable(&answer);
        let commands: Vec<_> = list.iter().map(|found| found.command.as_str()).collect();
        assert_eq!(commands, ["npx -y @a/x@1.2.0", "uvx p-mcp==0.3"]);
        assert_eq!(list[0].needs, ["K"]);
    }

    #[test]
    fn pages_become_plain_text() {
        let page = "<html><head><title>x</title></head><body><script>var a='<p>';</script><h1>Başlık</h1><p>Bir &amp; <b>iki</b></p><svg><path/></svg><ul><li>üç</li></ul></body></html>";
        assert_eq!(readable(page), "Başlık\nBir & iki\nüç");
        assert_eq!(readable("yarım <script>x"), "yarım");
    }

    #[tokio::test]
    async fn local_addresses_and_secrets_are_refused() {
        for address in [
            "http://127.0.0.1:11434/",
            "http://localhost/",
            "http://192.168.1.1/",
            "http://[::1]/",
            "file:///c:/x",
            "http://169.254.169.254/latest",
        ] {
            assert!(fetch(address).await.is_err(), "{address}");
        }
        assert!(
            !public("100.70.1.1".parse().unwrap()) && !public("::ffff:10.0.0.1".parse().unwrap())
        );
        assert!(public("93.184.216.34".parse().unwrap()));
        let (_stop, cancel) = watch::channel(false);
        let kit = Kit {
            web: true,
            ..Kit::default()
        };
        let calls = [call(
            "web_fetch",
            "https://example.com/?k=ghp_aaaaaaaaaaaaaaaaaaaaaaaa",
        )];
        let done = run(
            &calls,
            &kit,
            Agent::new(0),
            &Permits::default(),
            true,
            &Feed::default(),
            &cancel,
        )
        .await;
        assert!(done[0].output.contains("secret"));
    }

    #[tokio::test]
    async fn servers_are_listed_and_called_with_permission() -> Result<()> {
        if program("node").is_none() {
            return Ok(());
        }
        let folder = tempfile::tempdir()?;
        let script = folder.path().join("sunucu.js");
        std::fs::write(
            &script,
            r#"
let n = 0;
require('readline').createInterface({input: process.stdin}).on('line', line => {
  const m = JSON.parse(line); if (m.id === undefined) return;
  const say = result => console.log(JSON.stringify({jsonrpc: '2.0', id: m.id, result}));
  if (m.method === 'initialize') { console.log('uyarı satırı'); say({protocolVersion: '2025-06-18', capabilities: {}}); }
  if (m.method === 'tools/list') say({tools: [{name: 'say', description: 'Counts', inputSchema: {type: 'object', properties: {word: {type: 'string'}}, required: ['word']}}]});
  if (m.method === 'tools/call') say({content: [{type: 'text', text: m.params.arguments.word + ' ' + (++n)}]});
});"#,
        )?;
        let config = json!({"deneme":{"command":"node","args":[script]},"uzak":{"url":"http://x"}});
        let servers = listed(&config);
        assert_eq!(servers.len(), 1);
        let hub = Hub::default();
        let (tools, state) = hub.list(&servers).await;
        assert_eq!(state["deneme"], "1 araç hazır");
        let kit = Kit {
            servers,
            tools,
            hub,
            ..Kit::default()
        };
        assert!(
            kit.guide()
                .contains("deneme/say: Counts Input is a JSON object: {word:string}")
        );
        let (_stop, cancel) = watch::channel(false);
        let calls = [
            call("deneme/say", r#"{"word":"selam"}"#),
            call("deneme/say", r#"{"word":"selam"}"#),
            call("yok", ""),
        ];
        let (permits, feed) = (Permits::default(), Feed::default());
        let work = run(&calls, &kit, Agent::new(1), &permits, false, &feed, &cancel);
        let owner = async {
            while permits.first().is_none() {
                tokio::task::yield_now().await;
            }
            assert!(permits.first().unwrap().detail.contains("selam"));
            permits.decide("araç: deneme/say", true);
        };
        let (done, ()) = tokio::join!(work, owner);
        assert_eq!(done[0].output, "selam 1");
        assert_eq!(done[1].output, "selam 2", "bağlantı ve izin korunur");
        assert!(!done[2].passed);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "uses the network and real provider quota"]
    async fn live_web_tools() -> Result<()> {
        for query in ["github", "postgres"] {
            let found = registry(query).await?;
            println!("{query}: {}", found.len());
            for tool in found.iter().take(3) {
                println!("  {} | {} | {:?}", tool.name, tool.command, tool.needs);
            }
            assert!(!found.is_empty());
        }
        let kit = Kit {
            web: true,
            searcher: Some(String::new()),
            ..Kit::default()
        };
        let (_stop, cancel) = watch::channel(false);
        let calls = [
            call("web_fetch", "https://doc.rust-lang.org/std/option/"),
            call("web_search", "egui 0.32 release notes"),
        ];
        for ran in run(
            &calls,
            &kit,
            Agent::new(0),
            &Permits::default(),
            true,
            &Feed::default(),
            &cancel,
        )
        .await
        {
            println!(
                "{} {} {} sn\n{}",
                ran.command,
                ran.passed,
                ran.seconds,
                ran.output.chars().take(500).collect::<String>()
            );
            assert!(ran.passed);
        }
        Ok(())
    }
}
