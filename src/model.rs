use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Kadrodaki bir koltuk. Unvanı ve bağlı olduğu yönetici oturumda belirlenir.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct Agent(u8);

impl Agent {
    pub const MIN: usize = 1;
    pub const MAX: usize = 64;
    pub fn new(index: usize) -> Self {
        Self(index.min(Self::MAX - 1) as u8)
    }
    pub fn roster(count: usize) -> impl Iterator<Item = Self> {
        (0..count.min(Self::MAX)).map(Self::new)
    }
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
    pub fn name(self) -> &'static str {
        [
            "Alex", "Robin", "Charlie", "Jordan", "Taylor", "Morgan", "Casey", "Riley", "Jamie",
            "Avery", "Quinn", "Rowan", "Skyler", "Reese", "Finley", "Emerson", "Harper", "Parker",
            "Sage", "River", "Phoenix", "Blake", "Cameron", "Dakota", "Drew", "Eden", "Elliot",
            "Ellis", "Frankie", "Gray", "Hayden", "Jesse", "Jules", "Kai", "Kendall", "Lane",
            "Lennon", "Logan", "Marley", "Micah", "Noel", "Oakley", "Peyton", "Remy", "Rory",
            "Sasha", "Shay", "Sidney", "Spencer", "Sterling", "Sutton", "Tatum", "Toby", "Tyler",
            "Val", "Wren", "Ariel", "Arden", "Bailey", "Briar", "Dana", "Denver", "Devon", "Sam",
        ][self.index()]
    }
}

impl From<Agent> for String {
    fn from(agent: Agent) -> Self {
        format!("ajan_{}", agent.index() + 1)
    }
}
impl TryFrom<String> for Agent {
    type Error = &'static str;
    fn try_from(id: String) -> Result<Self, Self::Error> {
        // Önceki sürümün kayıtları sağlayıcı adıyla anılan koltuk kimlikleri taşır.
        let old = ["gpt", "claude", "oc_core", "oc_qa", "agy"];
        if let Some(index) = old.iter().position(|name| *name == id) {
            return Ok(Self::new(index));
        }
        // Küçük modeller "Ajan 2" veya yalnızca "2" yazabiliyor.
        let id = id.trim().to_lowercase();
        id.strip_prefix("ajan")
            .or_else(|| id.strip_prefix("expert"))
            .unwrap_or(&id)
            .trim_start_matches([' ', '_', '-'])
            .parse::<usize>()
            .ok()
            .filter(|id| (1..=Self::MAX).contains(id))
            .map(|id| Self::new(id - 1))
            .ok_or("Geçersiz ajan kimliği")
    }
}

/// Holding kademeleri. Küçük değer daha üst kademedir.
#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
pub enum Level {
    #[default]
    Auto,
    #[serde(alias = "CTO", alias = "cto")]
    Cto,
    #[serde(alias = "director", alias = "Bölge yöneticisi")]
    Director,
    #[serde(alias = "lead", alias = "Alt bölge yöneticisi")]
    Lead,
    #[serde(alias = "worker", alias = "Çalışan")]
    Worker,
}
impl Level {
    pub const CHAIN: [Self; 4] = [Self::Cto, Self::Director, Self::Lead, Self::Worker];
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Cto,
        Self::Director,
        Self::Lead,
        Self::Worker,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Otomatik",
            Self::Cto => "CTO",
            Self::Director => "Bölge yöneticisi",
            Self::Lead => "Alt bölge yöneticisi",
            Self::Worker => "Çalışan",
        }
    }
    pub fn duty(self) -> &'static str {
        match self {
            Self::Cto => {
                "You are the CTO. You break down the owner's goal, build the team, split the work into areas and review the delivery. You do not write code."
            }
            Self::Director => {
                "You are a regional director in charge of one area. You split the package from the CTO among your team, review the result and report up. You do not write code."
            }
            Self::Lead => {
                "You are a sub-area lead. You split your package into precise file-level tasks and review what the workers deliver. You do not write code."
            }
            Self::Worker | Self::Auto => {
                "You are an implementer. You fully code the task your manager gave you and stay within its scope."
            }
        }
    }
    /// Üst kademe daha uzun düşünür, uygulayıcılar hızlı çalışır.
    pub fn effort(self) -> &'static str {
        match self {
            Self::Cto => "high",
            Self::Director | Self::Lead => "medium",
            Self::Worker | Self::Auto => "low",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Seat {
    pub agent: Agent,
    pub level: Level,
    pub title: String,
    pub department: String,
    /// Tanınmayan yönetici oturumu düşürmez, şema varsayılan bağı kurar.
    #[serde(deserialize_with = "maybe_agent")]
    pub reports_to: Option<Agent>,
}

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
pub enum Connector {
    #[default]
    Default,
    Codex,
    Claude,
    OpenCode,
    Antigravity,
    Ollama,
}
impl Connector {
    /// Ollama ayrı bir sağlayıcı değildir, modelleri OpenCode listesinde görünür.
    /// Değer yalnızca eski kayıtlar ve yerel sınır için durur.
    pub const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::OpenCode, Self::Antigravity];
    /// Aynı anda açılacak süreç sayısı. Yerel modeller bellek yüzünden tek tek çalışır.
    pub fn default_limit(self) -> usize {
        if self.is_local() { 1 } else { 6 }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Kademe sırası",
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity",
            Self::Ollama => "Ollama · yerel",
        }
    }

    pub fn is_local(self) -> bool {
        self == Self::Ollama
    }
}

/// Bir sağlayıcıdaki tek bir model. Boş model sağlayıcının varsayılanıdır.
#[derive(Clone, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(default)]
pub struct Choice {
    pub connector: Connector,
    pub model: String,
}
/// OpenCode için canlı listeden çözülen seçimler. Model adları değiştikçe ayar eskimez.
pub const NVIDIA: &str = "@nvidia";
pub const FREE: &str = "@free";
pub const LOCAL: &str = "@ollama";

impl Choice {
    pub fn new(connector: Connector, model: &str) -> Self {
        Self {
            connector,
            model: model.into(),
        }
    }
    pub fn is_local(&self) -> bool {
        self.connector.is_local() || self.model == LOCAL || self.model.starts_with("ollama/")
    }
    /// Sohbet sırasındaki yeri: model değişse de sağlayıcı aynı kalır.
    pub fn slot(&self) -> &'static str {
        match self.connector {
            Connector::Claude => "Claude",
            Connector::Codex => "GPT",
            Connector::Antigravity => "Antigravity",
            _ if self.is_local() => "Yerel",
            Connector::OpenCode if self.model == NVIDIA || self.model.starts_with("nvidia/") => {
                "Nvidia"
            }
            Connector::OpenCode if self.model == FREE || self.model.starts_with("opencode/") => {
                "Ücretsiz"
            }
            _ => "OpenCode",
        }
    }
    /// Aynı sağlayıcının kendiliğinden seçilen modeli.
    pub fn automatic(&self) -> Self {
        let model = match self.slot() {
            "Nvidia" => NVIDIA,
            "Yerel" => LOCAL,
            "Ücretsiz" | "OpenCode" => FREE,
            _ => "",
        };
        Self::new(self.connector, model)
    }
    /// Ollama'nın ayrı sağlayıcı olduğu kayıtları OpenCode seçimine çevirir.
    pub fn modern(self) -> Self {
        // Antigravity önceden yalnızca Ollama modeli çalıştırıyordu, adları "model:etiket" biçimindedir.
        let old = self.connector == Connector::Antigravity && self.model.contains(':');
        if self.connector != Connector::Ollama && !old {
            return self;
        }
        let model = self.model.trim();
        let model = if model.is_empty() {
            LOCAL.to_owned()
        } else {
            format!("ollama/{model}")
        };
        Self {
            connector: Connector::OpenCode,
            model,
        }
    }
    pub fn label(&self) -> String {
        let model = match self.model.trim() {
            NVIDIA => "Nvidia modelleri",
            FREE => "ücretsiz modeller",
            LOCAL => "yerel model",
            model => model,
        };
        if model.is_empty() {
            format!("{} · varsayılan", self.connector.label())
        } else {
            format!("{} · {model}", self.connector.label())
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Avatar {
    pub skin: u8,
    pub hair: u8,
    pub style: u8,
    pub jacket: u8,
    pub accessory: u8,
}
impl Default for Avatar {
    fn default() -> Self {
        Self {
            skin: 0,
            hair: 0,
            style: 0,
            jacket: 9,
            accessory: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum Theme {
    /// Bilgisayarın ayarını izler.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Company {
    pub owner: String,
    pub avatar: Avatar,
    /// Kademe başına denenecek modeller. İlk uygun olan kullanılır.
    pub chains: BTreeMap<Level, Vec<Choice>>,
    /// Bütün sağlayıcılar kapalıyken kullanılan yerel model.
    pub local: Choice,
    pub local_enabled: bool,
    pub spread: bool,
    /// Ajanlar projenin kopyasında test ve derleme çalıştırabilir.
    pub commands: bool,
    /// Açıksa hiçbir komut için sahibin izni beklenmez.
    pub full_access: bool,
    /// Web araması ve sayfa okuma.
    pub web: bool,
    /// Açık MCP sunucularının adları.
    pub mcp: BTreeSet<String>,
    /// Elle eklenen MCP sunucuları: ad ve başlatma komutu.
    pub servers: BTreeMap<String, String>,
    /// Sunucuya geçecek ortam değişkenlerinin adları. Değerleri burada saklanmaz.
    pub server_env: BTreeMap<String, Vec<String>>,
    /// Açık eklentiler.
    pub plugins: BTreeSet<String>,
    /// Tek ajanlı sohbetin model sırası.
    pub chat: Vec<Choice>,
    /// Sohbette sağlayıcı başına seçilen düşünme seviyesi.
    pub thinking: BTreeMap<String, String>,
    /// Konuşmalardan öğrenilenler ortak hafızaya kendiliğinden eklenir.
    pub auto_memory: bool,
    pub theme: Theme,
    /// İstemciler her açılışta kurulur ve güncellenir.
    pub auto_update: bool,
    /// Giriş yapılmamış olsa da açılışta sorulmayan istemciler.
    pub no_sign_in: BTreeSet<Connector>,
    /// Kaç yönetici ve çalışan gerektiğine CTO karar verir.
    pub auto_staff: bool,
    pub staff_limit: usize,
    pub limits: BTreeMap<Connector, usize>,
    pub executables: BTreeMap<Connector, String>,
}
impl Default for Company {
    fn default() -> Self {
        use Connector::{Antigravity, Claude, Codex, OpenCode};
        let chain = |items: &[(Connector, &str)]| {
            items
                .iter()
                .map(|(connector, model)| Choice::new(*connector, model))
                .collect::<Vec<_>>()
        };
        Self {
            owner: "Sahip".into(),
            avatar: Avatar::default(),
            chains: BTreeMap::from([
                (
                    Level::Cto,
                    chain(&[
                        (Claude, "opus"),
                        (Codex, ""),
                        (Antigravity, ""),
                        (OpenCode, NVIDIA),
                        (OpenCode, FREE),
                    ]),
                ),
                (
                    Level::Director,
                    chain(&[
                        (Claude, "sonnet"),
                        (Codex, ""),
                        (Antigravity, ""),
                        (OpenCode, NVIDIA),
                        (OpenCode, FREE),
                    ]),
                ),
                (
                    Level::Lead,
                    chain(&[
                        (Claude, "sonnet"),
                        (Antigravity, ""),
                        (OpenCode, NVIDIA),
                        (OpenCode, FREE),
                        (Codex, ""),
                    ]),
                ),
                (
                    Level::Worker,
                    chain(&[
                        (OpenCode, NVIDIA),
                        (OpenCode, FREE),
                        (Antigravity, ""),
                        (Claude, "haiku"),
                        (Codex, ""),
                    ]),
                ),
            ]),
            local: Choice::new(Connector::OpenCode, LOCAL),
            local_enabled: true,
            spread: false,
            commands: true,
            full_access: false,
            web: true,
            mcp: BTreeSet::new(),
            servers: BTreeMap::new(),
            server_env: BTreeMap::new(),
            plugins: BTreeSet::new(),
            chat: chain(&[
                (Claude, "opus"),
                (Codex, ""),
                (Antigravity, ""),
                (OpenCode, NVIDIA),
                (OpenCode, FREE),
                (OpenCode, LOCAL),
            ]),
            thinking: BTreeMap::new(),
            auto_memory: true,
            theme: Theme::default(),
            auto_update: true,
            no_sign_in: BTreeSet::new(),
            auto_staff: true,
            staff_limit: 30,
            limits: BTreeMap::new(),
            executables: BTreeMap::new(),
        }
    }
}
impl Company {
    pub fn limit(&self, connector: Connector) -> usize {
        self.limits
            .get(&connector)
            .copied()
            .unwrap_or_else(|| connector.default_limit())
            .clamp(1, Agent::MAX)
    }
    /// Koltuğun model sırası: kendi seçimi, kademe zinciri ve en sonda yerel model.
    pub fn routes(&self, agent: Agent, profile: &AgentSettings, level: Level) -> Vec<Choice> {
        let mut chain = self.chains.get(&level).cloned().unwrap_or_default();
        if self.spread && level == Level::Worker && chain.len() > 1 {
            let shift = agent.index() % chain.len();
            chain.rotate_left(shift);
        }
        let mut routes = Vec::new();
        if profile.connector != Connector::Default {
            routes.push(Choice::new(profile.connector, &profile.model));
        }
        routes.extend(chain);
        // Yönetici modeli tükenirse yerele düşmeden önce alt kademelerin modelleri denenir.
        // Ters yön kapalıdır: çalışan kendiliğinden daha pahalı bir modele çıkmaz.
        for lower in Level::CHAIN.into_iter().filter(|other| *other > level) {
            routes.extend(self.chains.get(&lower).cloned().unwrap_or_default());
        }
        // Yerel modeller zincirin neresine yazılırsa yazılsın buluttan sonra denenir;
        // kullanıcının koltuğa özel seçimi bunun dışındadır.
        let own = usize::from(profile.connector != Connector::Default);
        routes[own..].sort_by_key(Choice::is_local);
        if self.local_enabled {
            routes.push(self.local.clone());
        }
        let mut seen = HashSet::new();
        routes
            .retain(|choice| choice.connector != Connector::Default && seen.insert(choice.clone()));
        routes
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum Mode {
    #[default]
    Think,
    Build,
    Both,
}
impl Mode {
    pub const ALL: [Self; 3] = [Self::Think, Self::Build, Self::Both];
    pub fn label(self) -> &'static str {
        match self {
            Self::Think => "Düşün",
            Self::Build => "Geliştir",
            Self::Both => "Düşün ve geliştir",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum Stage {
    #[default]
    Ready,
    Meeting,
    Handoff,
    Planning,
    Coding,
    Management,
    Review,
    Done,
    Stopped,
}
impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "Ofis hazır",
            Self::Meeting => "Toplantı",
            Self::Handoff => "Karar hazır",
            Self::Planning => "Planlama",
            Self::Coding => "Geliştirme",
            Self::Management => "CTO denetimi",
            Self::Review => "Teslim incelemesi",
            Self::Done => "Tamamlandı",
            Self::Stopped => "Kesildi",
        }
    }
    pub fn running(self) -> bool {
        matches!(
            self,
            Self::Meeting | Self::Planning | Self::Coding | Self::Management
        )
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum Status {
    #[default]
    Idle,
    Queued,
    Meeting,
    Planning,
    Coding,
    Reviewing,
    Waiting,
    Pass,
    Offline,
    Error,
    Done,
    Disabled,
    BudgetSkipped,
    AwaitingReview,
    Supervising,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Boşta",
            Self::Queued => "Sırada",
            Self::Meeting => "Toplantıda",
            Self::Planning => "Görev dağıtıyor",
            Self::Coding => "Kod üretiyor",
            Self::Reviewing => "İnceliyor",
            Self::Waiting => "Bağımlılık bekliyor",
            Self::Pass => "Katkı sunmadı",
            Self::Offline => "Bağlantı kapalı",
            Self::Error => "Hata",
            Self::Done => "Tamamlandı",
            Self::Disabled => "Kadro dışında",
            Self::BudgetSkipped => "Bütçe nedeniyle çağrılmadı",
            Self::AwaitingReview => "Yönetici incelemesi bekliyor",
            Self::Supervising => "Ekibini bekliyor",
        }
    }
    pub fn group(self) -> usize {
        match self {
            Self::Meeting | Self::Planning | Self::Coding | Self::Reviewing => 0,
            Self::Queued | Self::Waiting | Self::AwaitingReview | Self::Supervising => 1,
            Self::Offline | Self::Error => 3,
            Self::Disabled => 4,
            _ => 2,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Decision {
    pub id: String,
    pub revision: u32,
    pub goal: String,
    pub constraints: Vec<String>,
    pub choice: String,
    pub reason: String,
    pub evidence_refs: Vec<String>,
    pub acceptance: Vec<String>,
    pub out_of_scope: Vec<String>,
    pub open_questions: Vec<String>,
    pub revisit_if: String,
    pub pinned: bool,
}

fn maybe_agent<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<Agent>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(input)?;
    Ok(value.and_then(|value| {
        let id = value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned);
        Agent::try_from(id).ok()
    }))
}

/// Küçük modeller tek öğeli listeyi düz metin yazabiliyor.
fn list<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Loose {
        Many(Vec<serde_json::Value>),
        One(String),
        Number(serde_json::Number),
        Nothing(()),
    }
    let text = |value: serde_json::Value| match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    };
    Ok(match Loose::deserialize(input)? {
        Loose::Many(items) => items.into_iter().map(text).collect(),
        Loose::One(item) if item.trim().is_empty() => Vec::new(),
        Loose::One(item) => vec![item],
        Loose::Number(number) => vec![number.to_string()],
        Loose::Nothing(()) => Vec::new(),
    })
}

/// Çalışana verilen iş veya yöneticiye verilen paket. Paketler alt görevlere bölünür.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub owner: Agent,
    /// Görev süresince sahibinin unvanı.
    pub title: String,
    pub goal: String,
    pub brief: String,
    #[serde(deserialize_with = "list")]
    pub depends_on: Vec<String>,
    #[serde(deserialize_with = "list")]
    pub read: Vec<String>,
    #[serde(deserialize_with = "list")]
    pub write: Vec<String>,
    #[serde(deserialize_with = "list")]
    pub acceptance: Vec<String>,
    /// Yönetici yalnızca inceleme istedi, dosya değişmeyecek.
    pub read_only: bool,
    pub decision_revision: Option<u32>,
    pub state: Status,
    pub parent: Option<String>,
    pub attempt: u32,
    /// Yöneticinin düzeltme notu.
    pub note: String,
    /// Sahibinin teslim özeti veya hata nedeni.
    pub report: String,
    /// Görev başındaki kısa toplantıda söylenenler.
    pub talk: Vec<Opinion>,
    /// Toplantının kararı. Çalışan buna göre kodlar.
    pub agreed: Option<Decision>,
    /// Toplantı bitti, karar çıkmasa da yeniden yapılmaz.
    pub met: bool,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Opinion {
    pub agent: Agent,
    pub text: String,
    /// Başkalarının söylediğine ekleme.
    pub added: bool,
    /// Sözüne ekleme yaptığı kişi.
    pub to: Option<Agent>,
}
/// Belli sayıda iş teslim edilince yapılan ara toplantı.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Checkup {
    /// Toplantı başladığında teslim edilmiş iş sayısı.
    pub after: usize,
    pub talk: Vec<Opinion>,
    pub agreed: Option<Decision>,
}

/// Bütün ajanların paylaştığı hafızadaki tek bilgi.
#[derive(Clone, Debug, Default)]
pub struct Fact {
    pub id: i64,
    /// Yalnızca bir projeye değil, hepsine ait.
    pub everywhere: bool,
    pub text: String,
    /// Uzun açıklama. Modele yalnızca yer kalırsa gider.
    pub detail: String,
    /// Bilginin geldiği yer: Sohbet, Toplantı, Ofis veya Sahip.
    pub source: String,
    pub touched: i64,
}
/// Karşılaştırma için sadeleşmiş sözcükler. Türkçe ekler yüzünden sözcüğün yalnızca başına bakılır.
pub fn roots(text: &str) -> BTreeSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 2)
        .map(|word| word.chars().take(6).collect())
        .collect()
}
impl Fact {
    /// Soruyla ortak sözcük sayısı.
    pub fn fits(&self, wanted: &BTreeSet<String>) -> usize {
        let own = roots(&format!("{} {}", self.text, self.detail));
        own.intersection(wanted).count()
    }
    /// Aynı bilginin başka sözcüklerle yazılmış hâli mi?
    pub fn repeats(&self, text: &str) -> bool {
        let (own, new) = (roots(&self.text), roots(text));
        let same = own.intersection(&new).count();
        let all = own.union(&new).count();
        self.text.to_lowercase() == text.to_lowercase() || all >= 4 && same * 100 >= all * 85
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Message {
    pub id: String,
    pub agent: Option<Agent>,
    pub kind: String,
    pub text: String,
    /// Yanıtı veren model ve geçen süre. Eski kayıtlarda boştur.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub milliseconds: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Budget {
    /// Aşama başına en fazla model çağrısı. Sıfır değeri ekip büyüklüğüne göre hesaplanır.
    pub calls: u32,
    /// Tek çağrının süre sınırı. Sıfırsa sınır yoktur.
    pub seconds: u64,
    pub parallel: usize,
    pub token_limit: Option<u64>,
    /// Toplantıya en fazla kaç kişi çağrılacağı.
    pub meeting: usize,
    /// Her görevden önce kısa bir toplantı yapılıp karar alınsın.
    pub huddle: bool,
    /// Bu kadar iş teslim edilince ara toplantı yapılır. Sıfır kapatır.
    pub checkup: usize,
    /// Yöneticiler ekibinin teslimini incelesin.
    pub review: bool,
    pub revisions: u32,
}
impl Budget {
    pub fn call_cap(&self, agents: usize) -> u32 {
        if self.calls == 0 {
            let talk = if self.huddle {
                self.meeting as u32 * 3 + 2
            } else {
                0
            };
            12 + agents as u32 * (6 + talk)
        } else {
            self.calls
        }
    }
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            calls: 0,
            seconds: 0,
            parallel: 12,
            token_limit: None,
            meeting: 4,
            huddle: true,
            checkup: 3,
            review: true,
            revisions: 1,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Session {
    /// Yanıtı işlenmekte olan ajan, modeli ve süresi. Yeni mesajlara yazılır.
    #[serde(skip)]
    pub speaker: Option<(Agent, String, u64)>,
    pub id: i64,
    pub goal: String,
    pub mode: Mode,
    pub stage: Stage,
    pub demo: bool,
    pub paused: bool,
    pub auto_handoff: bool,
    pub budget: Budget,
    pub used: u32,
    pub statuses: Vec<Status>,
    pub messages: Vec<Message>,
    pub decisions: Vec<Decision>,
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub checkups: Vec<Checkup>,
    pub notice: String,
    #[serde(default)]
    pub calls: Vec<CallRecord>,
    #[serde(default)]
    pub estimated_tokens: u64,
    #[serde(default)]
    pub participants: Vec<Agent>,
    #[serde(default, alias = "project_manager")]
    pub cto: Option<Agent>,
    #[serde(default)]
    pub org: Vec<Seat>,
    /// Bu oturumda elle seçilen modeller: bütün ekip ve tek tek kişiler için.
    #[serde(default)]
    pub model: Option<Choice>,
    #[serde(default)]
    pub models: BTreeMap<Agent, Choice>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CallRecord {
    pub id: u32,
    pub agent: Agent,
    pub milliseconds: u64,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cached: Option<u64>,
    pub accepted: bool,
    #[serde(default)]
    pub estimated_tokens: u64,
    #[serde(default)]
    pub connector: Option<Connector>,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub error: String,
}
impl Session {
    pub fn leader(&self) -> Agent {
        self.cto.unwrap_or_default()
    }
    pub fn seat(&self, agent: Agent) -> Option<&Seat> {
        self.org.iter().find(|seat| seat.agent == agent)
    }
    pub fn status(&self, agent: Agent) -> Status {
        self.statuses
            .get(agent.index())
            .copied()
            .unwrap_or_default()
    }
    pub fn count(&self) -> [usize; 5] {
        let mut counts = [0; 5];
        for status in &self.statuses {
            counts[status.group()] += 1;
        }
        counts
    }
    pub fn stop(&mut self) {
        self.stage = Stage::Stopped;
        self.paused = false;
        for status in &mut self.statuses {
            if status.group() < 2 {
                *status = Status::Idle;
            }
        }
    }
    pub fn message(&mut self, agent: Option<Agent>, kind: &str, text: impl Into<String>) {
        let (model, milliseconds) = self
            .speaker
            .as_ref()
            .filter(|(speaker, ..)| Some(*speaker) == agent)
            .map(|(_, model, time)| (model.clone(), *time))
            .unwrap_or_default();
        self.messages.push(Message {
            id: format!("msg-{}", self.messages.len() + 1),
            agent,
            kind: kind.into(),
            text: text.into(),
            model,
            milliseconds,
        });
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub folder: String,
    #[serde(default)]
    pub sessions: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct AgentSettings {
    pub name: String,
    pub level: Level,
    /// Boş bırakılırsa koltuk kademe zincirini kullanır.
    pub connector: Connector,
    pub model: String,
    pub instruction: String,
    pub disabled: bool,
}
impl AgentSettings {
    pub fn display_name(&self, agent: Agent) -> &str {
        let name = self.name.trim();
        if name.is_empty() { agent.name() } else { name }
    }
}

pub fn resized_team(
    current: &[AgentSettings],
    saved: &[AgentSettings],
    count: usize,
) -> Vec<AgentSettings> {
    let count = count.clamp(Agent::MIN, Agent::MAX);
    let mut team = current.to_vec();
    team.truncate(count);
    for index in team.len()..count {
        team.push(saved.get(index).cloned().unwrap_or_default());
    }
    if team.iter().all(|profile| profile.disabled)
        && let Some(first) = team.first_mut()
    {
        first.disabled = false;
    }
    team
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_model_is_always_the_last_resort() {
        let mut company = Company::default();
        company.local.model = "ollama/yerel".into();
        for level in Level::CHAIN {
            for agent in Agent::roster(6) {
                let routes = company.routes(agent, &AgentSettings::default(), level);
                assert!(routes.len() > 2);
                let first_local = routes.iter().position(Choice::is_local);
                assert_eq!(first_local, Some(routes.len() - 1));
            }
        }
        let cto = company.routes(Agent::new(0), &AgentSettings::default(), Level::Cto);
        assert!(cto.contains(&Choice::new(Connector::Claude, "haiku")));
        let worker = company.routes(Agent::new(9), &AgentSettings::default(), Level::Worker);
        assert!(!worker.contains(&Choice::new(Connector::Claude, "opus")));
        let own = AgentSettings {
            connector: Connector::Codex,
            model: "özel".into(),
            ..AgentSettings::default()
        };
        assert_eq!(
            company.routes(Agent::new(3), &own, Level::Worker)[0],
            Choice::new(Connector::Codex, "özel")
        );
        // Çalışanlar hızlı Nvidia modelleriyle başlar. Dağıtma açılırsa tek sağlayıcıya yığılmaz.
        for i in 0..6 {
            let first = &company.routes(Agent::new(i), &AgentSettings::default(), Level::Worker)[0];
            assert_eq!(first.model, NVIDIA);
        }
        company.spread = true;
        let first = |i| {
            company.routes(Agent::new(i), &AgentSettings::default(), Level::Worker)[0].connector
        };
        assert_ne!(first(8), first(9));
    }

    #[test]
    fn records_from_the_previous_version_still_open() {
        let task: Task =
            serde_json::from_str(r#"{"id":"T-1","owner":"oc_core","goal":"x","state":"Done"}"#)
                .unwrap();
        assert_eq!(task.owner, Agent::new(2));
        let seat: Seat = serde_json::from_str(r#"{"agent":"Ajan 3","reports_to":""}"#).unwrap();
        assert_eq!((seat.agent, seat.reports_to), (Agent::new(2), None));
        let loose: Task =
            serde_json::from_str(r#"{"acceptance":"tek koşul","write":null,"depends_on":[1]}"#)
                .unwrap();
        assert_eq!(loose.acceptance, ["tek koşul"]);
        assert_eq!(loose.depends_on, ["1"]);
        let budget: Budget = serde_json::from_str(
            r#"{"calls":8,"seconds":180,"parallel":3,"routing":"Balanced","execution":"Managed"}"#,
        )
        .unwrap();
        assert_eq!(budget.calls, 8);
        assert_eq!(
            serde_json::to_string(&Agent::new(63)).unwrap(),
            "\"ajan_64\""
        );
        assert!(serde_json::from_str::<Agent>("\"ajan_65\"").is_err());
    }
}
