//! Ajanların projenin geçici kopyasında çalıştırdığı komutlar.
//! Test, derleme ve denetim komutları kendiliğinden çalışır. Ötekiler sahibin iznini bekler.
//! Kabuk açılmaz: her komut tek bir programdır, asıl proje klasörüne yazılmaz.
use crate::{
    memory::Result,
    model::Agent,
    providers::{self, Feed, Say},
    workspace::{Candidate, Verification, has_credentials},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, oneshot, watch};

const LIMIT: Duration = Duration::from_secs(300);
/// Sohbetteki ajanın asıl klasördeki komutları için.
pub const LONG: Duration = Duration::from_secs(600);
/// Sahip bu sürede yanıt vermezse ajan komutsuz devam eder.
const PATIENCE: Duration = Duration::from_secs(600);
/// Derlemeler bilgisayarı yormasın diye aynı anda en çok iki komut çalışır.
static GATE: Semaphore = Semaphore::const_new(2);

/// İzin bekleyen komut veya araç.
struct Ask {
    pub agent: Option<Agent>,
    /// İznin geçerli olacağı ad: komutun kendisi, araç adı veya site.
    pub key: String,
    pub detail: String,
    answer: oneshot::Sender<bool>,
}
/// Sahibin ekranında görünen izin isteği.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// Boşsa sohbetteki ajan ister.
    pub agent: Option<Agent>,
    pub key: String,
    pub detail: String,
}
#[derive(Default)]
struct Desk {
    waiting: Vec<Ask>,
    allowed: HashSet<String>,
}
/// Ajanlarla sahip arasındaki izin masası.
#[derive(Clone, Default)]
pub struct Permits(Arc<Mutex<Desk>>);
impl Permits {
    fn desk(&self) -> std::sync::MutexGuard<'_, Desk> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn first(&self) -> Option<Request> {
        let mut desk = self.desk();
        desk.waiting.retain(|ask| !ask.answer.is_closed());
        desk.waiting.first().map(|ask| Request {
            agent: ask.agent,
            key: ask.key.clone(),
            detail: ask.detail.clone(),
        })
    }
    /// Verilen izin aynı komut için uygulama kapanana kadar geçerlidir.
    pub fn decide(&self, key: &str, yes: bool) {
        let mut desk = self.desk();
        if yes {
            desk.allowed.insert(key.to_owned());
        }
        let (same, rest) = std::mem::take(&mut desk.waiting)
            .into_iter()
            .partition(|ask| ask.key == key);
        desk.waiting = rest;
        for ask in same {
            let _ = ask.answer.send(yes);
        }
    }
    pub async fn ask(
        &self,
        agent: impl Into<Option<Agent>>,
        key: &str,
        detail: &str,
        mut cancel: watch::Receiver<bool>,
    ) -> bool {
        let (answer, reply) = oneshot::channel();
        {
            let mut desk = self.desk();
            if desk.allowed.contains(key) {
                return true;
            }
            desk.waiting.push(Ask {
                agent: agent.into(),
                key: key.to_owned(),
                detail: detail.to_owned(),
                answer,
            });
        }
        tokio::select! {
            reply = tokio::time::timeout(PATIENCE, reply) => matches!(reply, Ok(Ok(true))),
            () = providers::cancelled(&mut cancel) => false,
        }
    }
}

/// Çözümlenmiş tek komut: çalışacağı alt klasör, program ve değişkenler.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    folder: String,
    words: Vec<String>,
}

/// `cd web && npm test` biçimini ayırır. Boru, yönlendirme ve değişken kabul edilmez.
fn parse(text: &str) -> std::result::Result<Vec<Line>, String> {
    let mut folder = String::new();
    let mut lines = Vec::new();
    for part in text.split("&&") {
        let words = split(part)?;
        match words.first().map(String::as_str) {
            None => return Err("The command is empty".into()),
            Some("cd") => {
                let to = words.get(1).map_or("", String::as_str).replace('\\', "/");
                let to = to.trim_start_matches("./").trim_end_matches('/');
                if words.len() != 2 || outside(to) {
                    return Err("cd takes one folder inside the project".into());
                }
                folder = if folder.is_empty() {
                    to.to_owned()
                } else {
                    format!("{folder}/{to}")
                };
            }
            Some(_) => lines.push(Line {
                folder: folder.clone(),
                words,
            }),
        }
    }
    if lines.is_empty() {
        return Err("There is no program to run".into());
    }
    Ok(lines)
}
fn outside(word: &str) -> bool {
    let word = word.replace('\\', "/");
    let value = word.rsplit('=').next().unwrap_or("");
    [word.as_str(), value].iter().any(|w| {
        w.starts_with('/')
            || w.starts_with('~')
            || w.split('/').any(|part| part == "..")
            || w.as_bytes().get(1) == Some(&b':') && w.as_bytes()[0].is_ascii_alphabetic()
    })
}
pub fn split(text: &str) -> std::result::Result<Vec<String>, String> {
    let (mut words, mut word, mut quote, mut open) = (Vec::new(), String::new(), None, false);
    for c in text.trim().chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                open = true;
            }
            (None, c) if c.is_whitespace() => {
                if open || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                open = false;
            }
            (_, '|' | ';' | '<' | '>' | '&' | '`' | '$' | '%' | '^' | '\n') => {
                return Err(format!(
                    "{c} is not supported. Write one plain program call, without a shell"
                ));
            }
            (_, c) => word.push(c),
        }
    }
    if quote.is_some() {
        return Err("A quote is not closed".into());
    }
    if open || !word.is_empty() {
        words.push(word);
    }
    Ok(words)
}

/// Yalnızca test, derleme ve denetim yapan bilinen çağrılar kendiliğinden çalışır.
fn routine(line: &Line) -> bool {
    let words: Vec<&str> = line.words.iter().map(String::as_str).collect();
    if words.iter().any(|word| outside(word)) {
        return false;
    }
    let script = |name: &str| {
        let head = name.split([':', '-']).next().unwrap_or("");
        let risky = ["release", "deploy", "publish", "install", "prod"];
        [
            "test",
            "tests",
            "lint",
            "check",
            "typecheck",
            "build",
            "format",
        ]
        .contains(&head)
            && !risky.iter().any(|word| name.contains(word))
    };
    let checker = |tool: &str| {
        [
            "tsc",
            "eslint",
            "vitest",
            "jest",
            "prettier",
            "biome",
            "svelte-check",
            "vue-tsc",
        ]
        .contains(&tool)
    };
    match words[..] {
        ["cargo", "test" | "check" | "build" | "clippy" | "fmt", ..] => {
            !words.iter().any(|w| w.starts_with("--config"))
        }
        ["npm" | "pnpm" | "yarn", "test", ..] => true,
        ["npm" | "pnpm" | "yarn", "run", name, ..] => script(name),
        ["npx", "--no-install", tool, ..] | ["pnpm", "exec", tool, ..] => checker(tool),
        ["npx", tool, ..] => checker(tool),
        ["node", "--check" | "--test", ..] => !words
            .iter()
            .any(|w| matches!(*w, "-e" | "--eval" | "-p" | "--print")),
        [
            "python" | "python3",
            "-m",
            "pytest" | "unittest" | "compileall" | "mypy" | "ruff",
            ..,
        ]
        | ["pytest" | "mypy", ..]
        | ["ruff", "check" | "format", ..]
        | ["go", "test" | "vet" | "build", ..]
        | ["dart", "analyze" | "test" | "format", ..]
        | ["flutter", "analyze" | "test", ..]
        | ["dotnet", "test" | "build", ..] => true,
        [tool, ..] => checker(tool),
        [] => false,
    }
}

pub fn program(name: &str) -> Option<PathBuf> {
    if name.contains(['/', '\\', ':']) {
        return None;
    }
    let names: Vec<String> = if cfg!(windows) && !name.contains('.') {
        ["exe", "cmd", "bat"]
            .map(|end| format!("{name}.{end}"))
            .to_vec()
    } else {
        vec![name.to_owned()]
    };
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

pub struct Ran {
    pub command: String,
    pub passed: bool,
    /// Sahip izin vermedi.
    pub denied: bool,
    pub seconds: u64,
    pub output: String,
}
impl Ran {
    pub fn refused(command: &str, why: &str) -> Self {
        Self {
            command: command.to_owned(),
            passed: false,
            denied: false,
            seconds: 0,
            output: why.to_owned(),
        }
    }
    pub fn denied(command: &str) -> Self {
        Self {
            denied: true,
            ..Self::refused(command, "The owner did not allow this. Continue without it")
        }
    }
    /// Modele giden özet.
    pub fn report(&self) -> String {
        format!(
            "=== {} ===\n{} after {} s\n{}\n",
            self.command,
            if self.passed { "PASSED" } else { "FAILED" },
            self.seconds,
            self.output
        )
    }
    /// Konuşma panelinde görünen satır.
    pub fn summary(&self) -> String {
        if self.denied {
            return format!("{}\nizin verilmedi", self.command);
        }
        let end = if self.passed {
            "başarılı"
        } else {
            "başarısız"
        };
        let mut text = format!("{}\n{end} · {} sn", self.command, self.seconds);
        if !self.passed {
            let tail: Vec<&str> = self
                .output
                .lines()
                .filter(|line| !line.trim().is_empty())
                .collect();
            for line in &tail[tail.len().saturating_sub(6)..] {
                text.push('\n');
                text.extend(line.chars().take(200));
            }
        }
        text
    }
}

fn tail(text: &str, limit: usize) -> String {
    let start = text.len().saturating_sub(limit);
    let start = (start..=text.len())
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(text.len());
    if start == 0 {
        text.trim().to_owned()
    } else {
        format!("[… earlier output cut]\n{}", text[start..].trim())
    }
}

/// Derleme çıktısı kopyalar arasında paylaşılır, bağımlılıklar her seferinde baştan derlenmez.
fn build_cache(root: &Path) -> PathBuf {
    use sha2::Digest;
    let name = sha2::Sha256::digest(root.to_string_lossy().to_lowercase().as_bytes());
    let name: String = name.iter().take(6).map(|b| format!("{b:02x}")).collect();
    std::env::temp_dir()
        .join("dusunme-ofisi-derleme")
        .join(name)
}

/// Anahtar taşıyan ortam değişkenleri başka programlara geçmez.
pub fn hide_secrets(cmd: &mut tokio::process::Command) {
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_uppercase();
        if ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL", "AUTH"]
            .iter()
            .any(|word| upper.contains(word))
        {
            cmd.env_remove(&name);
        }
    }
}

/// Çalışan komutun ekrandaki hâli.
#[derive(Clone, Debug)]
pub struct Running {
    pub command: String,
    pub since: Instant,
    /// Son çıktının geldiği an. Boşsa komut henüz bir şey yazmadı.
    pub heard: Option<Instant>,
    pub lines: Vec<String>,
    /// Arka plana alınabilmesi için işin numarası.
    pub id: u32,
}
type Watch<'a> = dyn Fn(Vec<String>) + Send + Sync + 'a;

/// Ekranda gösterilecek son satırlar.
#[derive(Default)]
struct Recent {
    data: Vec<u8>,
    secret: bool,
    fresh: bool,
    told: Option<Instant>,
}
impl Recent {
    /// Ekranın yenilenmesi gerekiyorsa doğru döner.
    fn add(&mut self, part: &[u8]) -> bool {
        if !part.is_empty() {
            self.fresh = true;
            self.take(part);
        }
        let due = self.fresh
            && self
                .told
                .is_none_or(|told| told.elapsed() >= Duration::from_millis(100));
        if due {
            self.fresh = false;
            self.told = Some(Instant::now());
        }
        due
    }
    fn take(&mut self, part: &[u8]) {
        self.data.extend_from_slice(part);
        // Anahtar bir kez görüldüyse komutun geri kalanı da gizli kalır.
        self.secret = self.secret || has_credentials(&String::from_utf8_lossy(&self.data));
        if self.data.len() > 16_000 {
            let start = self.data.len() - 8_000;
            let line = self.data[start..].iter().position(|b| *b == b'\n');
            self.data.drain(..start + line.map_or(0, |at| at + 1));
        }
    }
    fn lines(&self) -> Vec<String> {
        if self.secret {
            return vec!["Çıktıda gizli bilgi olabileceği için gösterilmiyor".into()];
        }
        let text = String::from_utf8_lossy(&self.data);
        let mut lines: Vec<String> = text
            .split(['\n', '\r'])
            .rev()
            .map(plain)
            .filter(|line| !line.trim().is_empty())
            .take(8)
            .collect();
        lines.reverse();
        lines
    }
}
/// Renk ve imleç kodlarını ayıklar.
fn plain(line: &str) -> String {
    let mut text = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                chars.by_ref().find(|c| ('@'..='~').contains(c));
            }
        } else if c == '\t' {
            text.push(' ');
        } else if !c.is_control() {
            text.push(c);
        }
    }
    text.trim_end().chars().take(200).collect()
}

async fn execute(
    line: &Line,
    copy: &Path,
    root: &Path,
    cancel: watch::Receiver<bool>,
    watch: &Watch<'_>,
) -> Result<(bool, String)> {
    let mut cmd = direct(line, copy)?;
    cmd.env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", build_cache(root));
    finish(cmd, LIMIT, cancel, watch).await
}
/// Kabuk açmadan doğrudan programı çalıştıran komut.
fn direct(line: &Line, base: &Path) -> Result<tokio::process::Command> {
    let folder = line.folder.split('/').filter(|part| !part.is_empty());
    let place = base.join(folder.collect::<PathBuf>());
    if !place.is_dir() {
        return Err(format!("There is no folder {}", line.folder).into());
    }
    let exe = program(&line.words[0])
        .ok_or_else(|| format!("{} is not installed on this computer", line.words[0]))?;
    let mut cmd = providers::command(&exe, &place);
    cmd.args(&line.words[1..]);
    hide_secrets(&mut cmd);
    Ok(cmd)
}
async fn finish(
    mut cmd: tokio::process::Command,
    limit: Duration,
    cancel: watch::Receiver<bool>,
    watch: &Watch<'_>,
) -> Result<(bool, String)> {
    cmd.env("CI", "1")
        .env("NO_COLOR", "1")
        .env("CARGO_TERM_COLOR", "never");
    let recent = Mutex::new(Recent::default());
    let heard = |part: &[u8]| {
        let mut recent = recent.lock().unwrap_or_else(PoisonError::into_inner);
        if recent.add(part) {
            watch(recent.lines());
        }
    };
    let result = providers::follow(cmd, limit, cancel, &heard).await?;
    let text = format!(
        "{}\n{}",
        tail(&String::from_utf8_lossy(&result.stdout), 7_000),
        tail(&String::from_utf8_lossy(&result.stderr), 5_000)
    );
    let mut text = text.trim().to_owned();
    if result.cut {
        text = format!(
            "Stopped because it was still running after {} minutes. Output so far:\n{text}",
            limit.as_secs() / 60
        );
    }
    Ok((result.success, text))
}

/// Bağımlılık klasörünü değiştiren komutlar asıl `node_modules` bağlantısını kullanamaz.
fn changes_packages(line: &Line) -> bool {
    matches!(line.words[0].as_str(), "npm" | "pnpm" | "yarn" | "npx") && !routine(line)
}

/// Adayın değişiklikleriyle birlikte yeni bir kopyada komutları sırayla çalıştırır.
pub async fn run(
    commands: &[String],
    candidate: &Candidate,
    agent: Agent,
    permits: &Permits,
    full_access: bool,
    feed: &Feed,
    cancel: &watch::Receiver<bool>,
) -> Vec<Ran> {
    let mut done = Vec::new();
    let mut ready = Vec::new();
    for command in commands
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .take(4)
    {
        let lines = match parse(command) {
            Ok(lines) => lines,
            Err(why) => {
                done.push(Ran::refused(command, &why));
                continue;
            }
        };
        if !full_access && !lines.iter().all(routine) {
            feed.say(Say::Phase(format!("İznini bekliyor: {command}")));
            if !permits.ask(agent, command, command, cancel.clone()).await {
                done.push(Ran::denied(command));
                continue;
            }
        }
        ready.push((command.to_owned(), lines));
    }
    if ready.is_empty() {
        return done;
    }
    feed.say(Say::Phase("Komut sırasında".into()));
    let mut stop = cancel.clone();
    let _turn = tokio::select! {
        turn = GATE.acquire() => turn,
        () = providers::cancelled(&mut stop) => return done,
    };
    let source = candidate.clone();
    let link = !ready
        .iter()
        .any(|(_, lines)| lines.iter().any(changes_packages));
    let copy = tokio::task::spawn_blocking(move || {
        let copy = source.materialize()?;
        if link {
            copy.link_packages(&source.root);
        }
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(copy)
    })
    .await
    .map_err(Into::into)
    .and_then(|copy| copy);
    let copy = match copy {
        Ok(copy) => copy,
        Err(error) => {
            for (command, _) in ready {
                done.push(Ran::refused(
                    &command,
                    &format!("The project copy could not be made: {error}"),
                ));
            }
            return done;
        }
    };
    for (command, lines) in ready {
        feed.say(Say::Phase(format!("Çalıştırıyor: {command}")));
        let started = Instant::now();
        let mut ran = Ran::refused(&command, "");
        for line in &lines {
            let command = &command;
            // Ekip görünümünde yer dar olduğu için yalnızca son satır görünür.
            let watch = move |lines: Vec<String>| {
                if let Some(line) = lines.last() {
                    feed.say(Say::Phase(format!("Çalıştırıyor: {command} · {line}")));
                }
            };
            let root = candidate.root.as_path();
            match execute(line, copy.path(), root, cancel.clone(), &watch).await {
                Ok((passed, output)) => {
                    ran.passed = passed;
                    ran.output = output;
                }
                Err(error) => {
                    ran.passed = false;
                    ran.output = error.to_string();
                }
            }
            if !ran.passed {
                break;
            }
        }
        if has_credentials(&ran.output) {
            ran.output = "The output is hidden because it may contain a secret".into();
        }
        ran.seconds = started.elapsed().as_secs();
        done.push(ran);
    }
    done
}

/// Komutu sistemin kabuğunda çalıştırır.
fn shell(command: &str, root: &Path) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let shell = std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
        let mut cmd = providers::command(Path::new(&shell), root);
        cmd.raw_arg(format!("/d /s /c \"chcp 65001>nul & {command}\""));
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = providers::command(Path::new("/bin/sh"), root);
        cmd.args(["-c", command]);
        cmd
    }
}

/// Arka planda süren iş: geliştirme sunucusu, izleyici gibi kendiliğinden bitmeyen komutlar.
struct Service {
    id: u32,
    command: String,
    since: Instant,
    output: String,
    heard: Option<Instant>,
    recent: Recent,
    /// Bittiyse nasıl bittiği ve başarılı olup olmadığı.
    ended: Option<(String, bool)>,
    stop: watch::Sender<bool>,
    /// Ajan bitmesini bekliyor.
    front: bool,
    /// Sahip arka plana alınmasını istedi.
    leave: bool,
}
impl Service {
    fn said(&self) -> String {
        if has_credentials(&self.output) {
            return "The output is hidden because it may contain a secret".into();
        }
        tail(self.output.trim(), 12_000)
    }
    fn told(&self) -> String {
        let seconds = self.since.elapsed().as_secs();
        let state = self
            .ended
            .as_ref()
            .map_or_else(|| format!("running for {seconds} s"), |end| end.0.clone());
        let mut output = self.said();
        if output.is_empty() {
            output = "[no output yet]".into();
        }
        format!(
            "Process {} · {state}\n{}\n\n{output}",
            self.id, self.command
        )
    }
}
/// Aynı anda arka planda sürebilecek iş sayısı.
const MOST: usize = 8;
/// Komutu bitene veya durdurulana kadar çalıştırır.
async fn carry_out(
    command: &str,
    root: &Path,
    cancel: watch::Receiver<bool>,
    heard: &(dyn Fn(&[u8]) + Send + Sync),
) -> Result<bool> {
    let long = Duration::from_secs(30 * 24 * 3_600);
    let lines = match parse(command) {
        Ok(lines) if lines.iter().all(|line| program(&line.words[0]).is_some()) => lines,
        _ => {
            let mut cmd = shell(command, root);
            hide_secrets(&mut cmd);
            plainly(&mut cmd);
            return Ok(providers::follow(cmd, long, cancel, heard).await?.success);
        }
    };
    for line in &lines {
        let mut cmd = direct(line, root)?;
        plainly(&mut cmd);
        let ended = providers::follow(cmd, long, cancel.clone(), heard).await?;
        if !ended.success || *cancel.borrow() {
            return Ok(false);
        }
    }
    Ok(true)
}
fn plainly(cmd: &mut tokio::process::Command) {
    cmd.env("CI", "1")
        .env("NO_COLOR", "1")
        .env("CARGO_TERM_COLOR", "never")
        .env("PYTHONUNBUFFERED", "1");
}
/// Yanıt bitse de çalışmayı sürdüren işler. Uygulama kapanınca hepsi durur.
#[derive(Clone, Default)]
pub struct Services(Arc<Mutex<Vec<Service>>>);
impl Services {
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<Service>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Başlatır ve ilk çıktısını görmek için kısa bir süre bekler.
    pub async fn start(&self, command: &str, root: &Path) -> Result<String> {
        if command.trim().is_empty() {
            return Err("The command is empty".into());
        }
        if self.active().len() >= MOST {
            return Err("Eight processes are already running. Stop one first".into());
        }
        let id = self.launch(command.trim(), root, false);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) && self.running(id) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.read(Some(id))
    }
    fn launch(&self, command: &str, root: &Path, front: bool) -> u32 {
        let (stop, cancel) = watch::channel(false);
        let id = {
            let mut list = self.list();
            // Bitmiş işlerin yalnızca sonuncuları okunabilir kalır.
            while list.len() >= 3 * MOST {
                let Some(old) = list.iter().position(|one| one.ended.is_some()) else {
                    break;
                };
                list.remove(old);
            }
            let id = list.iter().map(|one| one.id).max().unwrap_or(0) + 1;
            list.push(Service {
                id,
                command: command.to_owned(),
                since: Instant::now(),
                output: String::new(),
                heard: None,
                recent: Recent::default(),
                ended: None,
                stop,
                front,
                leave: false,
            });
            id
        };
        let (own, command, root) = (self.clone(), command.to_owned(), root.to_path_buf());
        tokio::spawn(async move {
            let heard = |part: &[u8]| {
                own.change(id, |one| {
                    one.recent.add(part);
                    if part.is_empty() {
                        return;
                    }
                    one.heard = Some(Instant::now());
                    one.output.push_str(&String::from_utf8_lossy(part));
                    if one.output.len() > 200_000 {
                        let cut = one.output.ceil_char_boundary(one.output.len() - 100_000);
                        one.output.drain(..cut);
                    }
                });
            };
            let result = carry_out(&command, &root, cancel.clone(), &heard).await;
            let ended = match result {
                _ if *cancel.borrow() => ("stopped".to_owned(), false),
                Ok(true) => ("finished successfully".to_owned(), true),
                Ok(false) => ("ended with an error".to_owned(), false),
                Err(error) => {
                    own.change(id, |one| one.output.push_str(&error.to_string()));
                    ("could not run".to_owned(), false)
                }
            };
            own.change(id, |one| one.ended = Some(ended));
        });
        id
    }
    /// Beklenen komutu arka plana alır, ajan beklemeyi bırakıp sürdürür.
    pub fn leave(&self, id: u32) {
        self.change(id, |one| one.leave = true);
    }
    fn change(&self, id: u32, with: impl FnOnce(&mut Service)) {
        if let Some(one) = self.list().iter_mut().find(|one| one.id == id) {
            with(one);
        }
    }
    fn running(&self, id: u32) -> bool {
        let list = self.list();
        list.iter().any(|one| one.id == id && one.ended.is_none())
    }
    /// Tek işin çıktısı veya numara verilmezse bütün işlerin durumu.
    pub fn read(&self, id: Option<u32>) -> Result<String> {
        let list = self.list();
        let Some(id) = id else {
            let all: Vec<String> = list
                .iter()
                .map(|one| one.told().lines().take(2).collect::<Vec<_>>().join(" · "))
                .collect();
            return Ok(if all.is_empty() {
                "No background process was started".into()
            } else {
                all.join("\n")
            });
        };
        let one = list.iter().find(|one| one.id == id);
        Ok(one
            .ok_or_else(|| format!("There is no process {id}"))?
            .told())
    }
    pub async fn stop(&self, id: u32) -> Result<String> {
        self.read(Some(id))?;
        self.halt(id);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(6) && self.running(id) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        self.read(Some(id))
    }
    /// Durma isteği gönderir, bitmesini beklemez.
    pub fn halt(&self, id: u32) {
        self.change(id, |one| {
            one.stop.send_replace(true);
        });
    }
    pub async fn stop_all(&self) {
        let ids: Vec<u32> = self
            .list()
            .iter()
            .filter(|one| one.ended.is_none())
            .map(|one| one.id)
            .collect();
        for id in &ids {
            self.halt(*id);
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) && ids.iter().any(|id| self.running(*id)) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    /// Süren işler: numara, komut ve başlama anı.
    pub fn active(&self) -> Vec<(u32, String, Instant)> {
        let list = self.list();
        list.iter()
            .filter(|one| one.ended.is_none() && !one.front)
            .map(|one| (one.id, one.command.clone(), one.since))
            .collect()
    }
}

/// Web sayfasını veya yerel HTML dosyasını penceresiz tarayıcıda açıp görüntüsünü alır.
pub async fn capture(
    address: &str,
    (width, height): (u32, u32),
    cancel: watch::Receiver<bool>,
) -> Result<Vec<u8>> {
    let exe =
        installed_browser().ok_or("Chrome, Edge or Chromium is not installed on this computer")?;
    let dir = tempfile::tempdir()?;
    let shot = dir.path().join("sayfa.png");
    let mut cmd = providers::command(&exe, dir.path());
    hide_secrets(&mut cmd);
    // Boş profil: kullanıcının oturumları ve çerezleri kullanılmaz.
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--hide-scrollbars",
        "--no-first-run",
    ])
    .args([
        "--no-default-browser-check",
        "--disable-extensions",
        "--mute-audio",
    ])
    .arg(format!(
        "--user-data-dir={}",
        dir.path().join("profil").display()
    ))
    .arg(format!("--window-size={width},{height}"))
    .arg("--virtual-time-budget=8000")
    .arg(format!("--screenshot={}", shot.display()))
    .arg(address);
    let ended = providers::follow(cmd, Duration::from_secs(60), cancel, &|_| {}).await?;
    std::fs::read(&shot).map_err(|_| {
        let why = String::from_utf8_lossy(&ended.stderr);
        format!("The page could not be captured. {}", tail(why.trim(), 600)).into()
    })
}
pub fn installed_browser() -> Option<PathBuf> {
    let known = [
        "Google/Chrome/Application/chrome.exe",
        "Microsoft/Edge/Application/msedge.exe",
        "BraveSoftware/Brave-Browser/Application/brave.exe",
    ];
    let bases = ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"];
    let windows = known.iter().flat_map(|path| {
        bases
            .iter()
            .filter_map(move |base| Some(PathBuf::from(std::env::var_os(base)?).join(path)))
    });
    let mac = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ];
    let named = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
    ];
    windows
        .chain(mac.iter().map(PathBuf::from))
        .find(|path| path.is_file())
        .or_else(|| named.iter().find_map(|name| program(name)))
}

/// Sohbetteki ajanın komutu. Geçici kopyada değil, projenin kendi klasöründe çalışır.
/// Bilinen test ve derleme komutları dışındakiler izin ister. Boru gibi kabuk özellikleri de izinle açılır.
/// Süre dolunca, sahip isteyince veya araya mesaj girince komut durmaz, arka plana geçer.
pub struct Project<'a> {
    pub root: &'a Path,
    pub permits: &'a Permits,
    pub full_access: bool,
    pub services: &'a Services,
    /// Ajanın bekleyeceği en uzun süre.
    pub limit: Duration,
    pub cancel: watch::Receiver<bool>,
    pub show: &'a (dyn Fn(Running) + Send + Sync),
    /// Sahibin yeni mesajı var mı?
    pub called: &'a (dyn Fn() -> bool + Send + Sync),
}
pub async fn in_project(command: &str, place: Project<'_>) -> Ran {
    let command = command.trim();
    if command.is_empty() {
        return Ran::refused(command, "The command is empty");
    }
    let known = parse(command).is_ok_and(|lines| lines.iter().all(routine));
    let mut cancel = place.cancel.clone();
    if !known
        && !place.full_access
        && !place
            .permits
            .ask(None, command, command, cancel.clone())
            .await
    {
        return Ran::denied(command);
    }
    let services = place.services;
    let started = Instant::now();
    let id = services.launch(command, place.root, true);
    let now = |one: &Service| Running {
        command: command.to_owned(),
        since: started,
        heard: one.heard,
        lines: one.recent.lines(),
        id,
    };
    let look = |with: &dyn Fn(&Service) -> Running| {
        let list = services.list();
        list.iter().find(|one| one.id == id).map(with)
    };
    let mut seen = None;
    let mut told = false;
    let away = loop {
        if let Some(now) = look(&now)
            && (!told || now.heard != seen)
        {
            (seen, told) = (now.heard, true);
            (place.show)(now);
        }
        if !services.running(id) {
            break false;
        }
        let asked = services.list().iter().any(|one| one.id == id && one.leave);
        let called = started.elapsed() > Duration::from_secs(2) && (place.called)();
        if asked || called || started.elapsed() > place.limit {
            break true;
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(60)) => {}
            () = providers::cancelled(&mut cancel) => {
                let _ = services.stop(id).await;
                break false;
            }
        }
    };
    let mut ran = Ran::refused(command, "");
    services.change(id, |one| {
        one.front = false;
        if away {
            ran.passed = true;
            ran.output = format!(
                "Still running after {} s, so it was moved to the background as process {id}. It goes on by itself: use read_process to see its output later and stop_process to end it. Output so far:\n{}",
                started.elapsed().as_secs(),
                one.said()
            );
        } else {
            ran.passed = one.ended.as_ref().is_some_and(|end| end.1);
            ran.output = one.said();
        }
    });
    if !away {
        // Biten komutun sonucu ajana verildi, listede yer tutmaz.
        services.list().retain(|one| one.id != id);
    }
    ran.seconds = started.elapsed().as_secs();
    ran
}

/// Teslimdeki değişiklikleri projenin bütün test komutlarıyla sınar.
pub async fn verify(
    checks: &[String],
    candidate: Candidate,
    cancel: &watch::Receiver<bool>,
) -> Result<Verification> {
    let root = candidate.root.clone();
    let copy = tokio::task::spawn_blocking(move || {
        let copy = candidate.materialize()?;
        copy.link_packages(&candidate.root);
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(copy)
    })
    .await??;
    let (mut passed, mut report) = (true, String::new());
    for check in checks {
        for line in parse(check)? {
            let (good, output) =
                execute(&line, copy.path(), &root, cancel.clone(), &|_| {}).await?;
            passed &= good;
            let end = if good { "başarılı" } else { "başarısız" };
            report.push_str(&format!("{check} · {end}\n{output}\n\n"));
        }
    }
    Ok(tokio::task::spawn_blocking(move || copy.complete(passed, report)).await?)
}

/// Projenin kendi test komutları. İç içe Cargo paketlerinde yalnızca en üstteki kullanılır.
pub fn checks(candidate: &Candidate) -> Vec<String> {
    // Kapsam tek dosya olsa bile test ayarı üst klasörlerden bulunur.
    let mut folders = HashSet::from([String::new()]);
    for path in candidate.files.keys() {
        folders.extend(path.match_indices('/').map(|(at, _)| path[..at].to_owned()));
    }
    let find = |name: &str| -> Vec<String> {
        let mut found: Vec<String> = folders
            .iter()
            .filter(|dir| candidate.root.join(dir).join(name).is_file())
            .cloned()
            .collect();
        found.sort_by_key(|dir| (dir.len(), dir.clone()));
        let mut top: Vec<String> = Vec::new();
        for dir in found {
            let covered = top
                .iter()
                .any(|up| up.is_empty() || dir == *up || dir.starts_with(&format!("{up}/")));
            if !covered {
                top.push(dir);
            }
        }
        top
    };
    let place = |dir: String, command: &str| {
        if dir.is_empty() {
            command.to_owned()
        } else {
            format!("cd \"{dir}\" && {command}")
        }
    };
    let mut list: Vec<String> = find("Cargo.toml")
        .into_iter()
        .map(|dir| place(dir, "cargo test"))
        .collect();
    for dir in find("package.json") {
        let file = candidate.root.join(&dir).join("package.json");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let package: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let script = package["scripts"]["test"].as_str().unwrap_or("");
        if !script.is_empty() && !script.contains("no test specified") {
            list.push(place(dir, "npm test"));
        }
    }
    for (file, command) in [
        ("pubspec.yaml", "flutter test"),
        ("go.mod", "go test ./..."),
        ("pyproject.toml", "python -m pytest"),
    ] {
        list.extend(find(file).into_iter().map(|dir| place(dir, command)));
    }
    list.truncate(6);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auto(text: &str) -> bool {
        parse(text).is_ok_and(|lines| lines.iter().all(routine))
    }

    #[test]
    fn checks_run_freely_and_everything_else_asks() {
        for text in [
            "cargo test",
            "cd app/web && npm test",
            "npm run test:unit -- --grep \"boş arama\"",
            "npx tsc --noEmit",
            "node --test src/a.test.js",
            "python -m pytest tests",
            "flutter analyze",
        ] {
            assert!(auto(text), "{text}");
        }
        for text in [
            "npm install left-pad",
            "npm run android:release",
            "npm run build-release",
            "node -e \"x\"",
            "node --test --eval x",
            "cargo run",
            "cargo test --manifest-path ../../x/Cargo.toml",
            "cargo test --target-dir=C:/x",
            "git push",
            "python -c x",
            "powershell -c x",
            "npx firebase-tools deploy",
            "python -m pytest D:/dev",
        ] {
            assert!(!auto(text), "{text}");
        }
        for text in [
            "cargo test | tee x",
            "echo a > b",
            "cd .. && cargo test",
            "cd /x && npm test",
            "echo $HOME",
            "",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[tokio::test]
    async fn owner_decides_on_unusual_commands() {
        let permits = Permits::default();
        let (_stop, cancel) = watch::channel(false);
        let ask = tokio::spawn({
            let (permits, cancel) = (permits.clone(), cancel.clone());
            async move { permits.ask(Agent::new(2), "npm install", "", cancel).await }
        });
        while permits.first().is_none() {
            tokio::task::yield_now().await;
        }
        permits.decide("npm install", true);
        assert!(ask.await.unwrap());
        assert!(permits.first().is_none());
        assert!(
            permits.ask(Agent::new(1), "npm install", "", cancel).await,
            "aynı komut yeniden sorulmaz"
        );
        let (stop, cancel) = watch::channel(true);
        assert!(!permits.ask(Agent::new(1), "git push", "", cancel).await);
        drop(stop);
    }

    #[tokio::test]
    async fn full_access_never_waits_for_the_owner() -> Result<()> {
        let folder = tempfile::tempdir()?;
        std::fs::write(folder.path().join("a.txt"), "x")?;
        let candidate = Candidate::scan(folder.path().into(), Vec::new())?;
        let (_stop, cancel) = watch::channel(false);
        let commands = ["cargo --version".to_owned()];
        let permits = Permits::default();
        let (agent, feed) = (Agent::new(0), Feed::default());
        let done = run(&commands, &candidate, agent, &permits, true, &feed, &cancel).await;
        assert!(done[0].passed, "{}", done[0].output);
        let waiting = run(
            &commands, &candidate, agent, &permits, false, &feed, &cancel,
        );
        let answer = async {
            while permits.first().is_none() {
                tokio::task::yield_now().await;
            }
            permits.decide(&commands[0], false);
        };
        let (done, ()) = tokio::join!(waiting, answer);
        assert!(done[0].denied && done[0].summary().ends_with("izin verilmedi"));
        Ok(())
    }

    #[tokio::test]
    async fn commands_see_the_candidate_but_never_touch_the_project() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let root = folder.path();
        std::fs::create_dir_all(root.join("web/node_modules/paket"))?;
        std::fs::write(
            root.join("web/node_modules/paket/index.js"),
            "module.exports = 7;",
        )?;
        std::fs::write(
            root.join("web/a.test.js"),
            "require('node:test')('x', () => { require('node:fs').writeFileSync('iz.txt', 'x'); if (require('paket') !== 7 || require('./deger') !== 2) throw new Error('eski'); });",
        )?;
        std::fs::write(root.join("web/deger.js"), "module.exports = 1;")?;
        let mut candidate = Candidate::scan(root.into(), Vec::new())?;
        let (_stop, cancel) = watch::channel(false);
        let go = async |candidate: &Candidate| {
            let commands = ["cd web && node --test a.test.js".to_owned()];
            run(
                &commands,
                candidate,
                Agent::new(0),
                &Permits::default(),
                false,
                &Feed::default(),
                &cancel,
            )
            .await
        };
        if program("node").is_none() {
            return Ok(());
        }
        let first = go(&candidate).await;
        assert!(
            !first[0].passed && first[0].output.contains("eski"),
            "{}",
            first[0].output
        );
        candidate.load("web/deger.js")?;
        candidate
            .revised
            .insert("web/deger.js".into(), "module.exports = 2;".into());
        let second = go(&candidate).await;
        assert!(second[0].passed, "{}", second[0].output);
        assert!(!root.join("web/iz.txt").exists(), "asıl klasör değişmez");
        assert!(
            root.join("web/node_modules/paket/index.js").is_file(),
            "bağlantı silinirken paketler kalır"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("web/deger.js"))?,
            "module.exports = 1;"
        );
        Ok(())
    }

    /// Gerçek bir projenin kopyasında komut: DUSUNME_OFISI_PROJECT ve DUSUNME_OFISI_COMMAND.
    #[tokio::test]
    #[ignore = "needs a real project"]
    async fn live_command_in_a_real_project() -> Result<()> {
        let root = PathBuf::from(std::env::var("DUSUNME_OFISI_PROJECT")?);
        let candidate = Candidate::scan(root, Vec::new())?;
        println!("bulunan testler {:?}", checks(&candidate));
        let copy = candidate.materialize()?;
        let mut folders = vec![copy.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder)?.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                assert!(
                    ![".key", ".env", ".jks"]
                        .iter()
                        .any(|end| name.ends_with(end)),
                    "{name}"
                );
                assert_ne!(name, "nvidia.local.json");
                if entry.file_type()?.is_dir() {
                    folders.push(entry.path());
                }
            }
        }
        let (_stop, cancel) = watch::channel(false);
        let commands = [std::env::var("DUSUNME_OFISI_COMMAND")?];
        let started = Instant::now();
        let done = run(
            &commands,
            &candidate,
            Agent::new(0),
            &Permits::default(),
            false,
            &Feed::default(),
            &cancel,
        )
        .await;
        println!("{:?}\n{}", started.elapsed(), done[0].report());
        assert!(done[0].seconds > 0);
        Ok(())
    }

    /// Gradle gibi araçlar iş bitince çıktı borusunu tutan bir hizmet bırakır.
    fn here<'a>(
        root: &'a Path,
        cancel: watch::Receiver<bool>,
        show: &'a (dyn Fn(Running) + Send + Sync),
    ) -> Project<'a> {
        static PERMITS: std::sync::OnceLock<Permits> = std::sync::OnceLock::new();
        Project {
            root,
            permits: PERMITS.get_or_init(Permits::default),
            full_access: true,
            services: Box::leak(Box::default()),
            limit: LONG,
            cancel,
            show,
            called: &|| false,
        }
    }

    #[tokio::test]
    async fn a_waiting_command_moves_to_the_background_when_the_owner_speaks() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (stop, cancel) = watch::channel(false);
        let forever = if cfg!(windows) {
            "echo basladi& ping -t 127.0.0.1 >nul"
        } else {
            "echo basladi; sleep 600"
        };
        let mut place = here(folder.path(), cancel, &|_| {});
        place.called = &|| true;
        let services = place.services;
        let ran = in_project(forever, place).await;
        assert!(
            ran.passed && ran.output.contains("process 1"),
            "{}",
            ran.output
        );
        assert!(ran.output.contains("basladi") && services.active().len() == 1);
        services.stop(1).await?;

        let place = here(folder.path(), stop.subscribe(), &|_| {});
        let services = place.services;
        let work = in_project(forever, place);
        let owner = async {
            tokio::time::sleep(Duration::from_millis(700)).await;
            assert!(
                services.active().is_empty(),
                "beklenen komut arka plan sayılmaz"
            );
            services.leave(1);
        };
        let (ran, ()) = tokio::join!(work, owner);
        assert!(ran.passed && services.active().len() == 1);
        services.stop(1).await?;

        let place = here(folder.path(), stop.subscribe(), &|_| {});
        let services = place.services;
        let work = in_project(forever, place);
        let owner = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            stop.send_replace(true);
        };
        let (ran, ()) = tokio::join!(work, owner);
        assert!(
            !ran.passed && !services.running(1),
            "durdurunca komut da biter"
        );
        Ok(())
    }

    #[tokio::test]
    async fn background_processes_outlive_the_call_and_can_be_stopped() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let services = Services::default();
        let forever = if cfg!(windows) {
            "echo hazir& ping -t 127.0.0.1 >nul"
        } else {
            "echo hazir; sleep 600"
        };
        let told = services.start(forever, folder.path()).await?;
        assert!(told.contains("hazir") && told.contains("running"), "{told}");
        assert_eq!(services.active().len(), 1);
        let told = services.start("echo bitti", folder.path()).await?;
        assert!(told.contains("finished successfully"), "{told}");
        assert!(services.read(None)?.lines().count() == 2);
        assert!(services.stop(1).await?.contains("stopped"));
        assert!(services.active().is_empty() && services.read(Some(9)).is_err());
        Ok(())
    }

    /// Kurulu tarayıcı gerekir.
    #[tokio::test]
    #[ignore = "needs a browser"]
    async fn a_page_is_captured_as_a_picture() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("a.html");
        std::fs::write(&file, "<body style='background:#c81e1e'>")?;
        let url = reqwest::Url::from_file_path(&file).unwrap();
        let (_stop, cancel) = watch::channel(false);
        let data = capture(url.as_str(), (640, 480), cancel).await?;
        let picture = image::load_from_memory(&data)?.to_rgb8();
        println!("{:?} {:?}", picture.dimensions(), picture.get_pixel(50, 50));
        assert_eq!(picture.get_pixel(50, 50).0, [200, 30, 30]);
        Ok(())
    }

    #[tokio::test]
    async fn a_service_left_behind_does_not_hold_the_command() -> Result<()> {
        if program("node").is_none() {
            return Ok(());
        }
        let folder = tempfile::tempdir()?;
        std::fs::write(
            folder.path().join("a.js"),
            "require('node:child_process').spawn(process.execPath, ['-e', 'setTimeout(() => {}, 40000)'], { stdio: 'inherit' }).unref(); console.log('BUILD SUCCESSFUL');",
        )?;
        let (_stop, cancel) = watch::channel(false);
        let seen = Mutex::new(Vec::new());
        let show = |now: Running| seen.lock().unwrap().push(now);
        let ran = in_project("node a.js", here(folder.path(), cancel, &show)).await;
        assert!(
            ran.passed && ran.output == "BUILD SUCCESSFUL",
            "{}",
            ran.output
        );
        assert!(ran.seconds < 15, "{} sn", ran.seconds);
        let seen = seen.into_inner()?;
        assert!(seen[0].heard.is_none(), "başladığı an görünür");
        assert_eq!(seen.last().unwrap().lines, ["BUILD SUCCESSFUL"]);
        Ok(())
    }

    /// Gerçek bir araçla klasörde komut: DUSUNME_OFISI_PROJECT ve DUSUNME_OFISI_COMMAND.
    #[tokio::test]
    #[ignore = "needs a real tool"]
    async fn live_command_in_the_project_folder() -> Result<()> {
        let root = PathBuf::from(std::env::var("DUSUNME_OFISI_PROJECT")?);
        let command = std::env::var("DUSUNME_OFISI_COMMAND")?;
        let (_stop, cancel) = watch::channel(false);
        let show = |now: Running| {
            let last = now.lines.last().map_or("-", String::as_str);
            println!("{:>5} ms  {last}", now.since.elapsed().as_millis());
        };
        let ran = in_project(&command, here(&root, cancel, &show)).await;
        println!("{}", ran.report());
        assert!(ran.passed);
        Ok(())
    }

    #[tokio::test]
    async fn a_command_that_runs_too_long_keeps_its_output() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let long = if cfg!(windows) {
            "echo basladi& ping -n 40 127.0.0.1 >nul"
        } else {
            "echo basladi; sleep 40"
        };
        let cmd = shell(long, folder.path());
        let (_stop, cancel) = watch::channel(false);
        let (passed, text) = finish(cmd, Duration::from_secs(4), cancel, &|_| {}).await?;
        assert!(
            !passed && text.starts_with("Stopped") && text.ends_with("basladi"),
            "{text}"
        );
        Ok(())
    }

    #[test]
    fn the_screen_shows_the_last_lines_without_secrets() {
        let mut recent = Recent::default();
        recent.add(b"> Task :app\r\n\x1b[32m 10%\x1b[0m\r 20%\n\n");
        assert_eq!(recent.lines(), ["> Task :app", " 10%", " 20%"]);
        recent.add(format!("{}\n", "satır\n".repeat(9_000)).as_bytes());
        assert!(recent.data.len() <= 16_000 && recent.lines().len() == 8);
        recent.add(format!("x ghp_{}\n", "a1".repeat(18)).as_bytes());
        recent.add("devam\n".repeat(4_000).as_bytes());
        assert!(recent.lines().len() == 1 && recent.lines()[0].contains("gizli"));
    }

    #[test]
    fn project_tests_are_found_in_subfolders() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let root = folder.path();
        for (path, text) in [
            ("app/Cargo.toml", "[workspace]"),
            ("app/rust/api/Cargo.toml", "[package]"),
            (
                "app/web/package.json",
                r#"{"scripts":{"test":"node --test"}}"#,
            ),
            ("docs/package.json", r#"{"scripts":{"start":"x"}}"#),
        ] {
            std::fs::create_dir_all(root.join(path).parent().unwrap())?;
            std::fs::write(root.join(path), text)?;
        }
        let candidate = Candidate::scan(root.into(), Vec::new())?;
        assert_eq!(
            checks(&candidate),
            ["cd \"app\" && cargo test", "cd \"app/web\" && npm test"]
        );
        Ok(())
    }
}
