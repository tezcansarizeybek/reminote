use crate::model::{
    Agent, AgentSettings, Choice, Company, Connector, FREE, Fact, LOCAL, Level, NVIDIA, Project,
    Session,
};
use crate::workspace::Candidate;
use crate::{chat::Chat, cloud::Link, providers::Pulse};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub fn data_folder() -> Result<PathBuf> {
    if let Some(folder) = std::env::var_os("DUSUNME_OFISI_DATA").map(PathBuf::from) {
        std::fs::create_dir_all(&folder)?;
        return Ok(folder);
    }
    let root = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
    };
    let folder = root
        .ok_or("Kullanıcı veri dizini bulunamadı")?
        .join("DusunmeOfisi");
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

pub struct Memory(Connection);
impl Memory {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON;
            CREATE TABLE IF NOT EXISTS projects(id INTEGER PRIMARY KEY, name TEXT NOT NULL, folder TEXT NOT NULL, touched INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS sessions(id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE, revision INTEGER NOT NULL DEFAULT 0, data TEXT NOT NULL);
            CREATE INDEX IF NOT EXISTS sessions_project ON sessions(project_id,id);
            CREATE TABLE IF NOT EXISTS chats(id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE, touched INTEGER NOT NULL, title TEXT NOT NULL, data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS meetings(id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE, touched INTEGER NOT NULL, title TEXT NOT NULL, data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS facts(id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE, touched INTEGER NOT NULL, text TEXT NOT NULL, source TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS cloud(key TEXT PRIMARY KEY, kind TEXT NOT NULL, local INTEGER, mark TEXT NOT NULL, project TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS preferences(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS deliveries(session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE, call_id TEXT NOT NULL, PRIMARY KEY(session_id,call_id));
            CREATE TABLE IF NOT EXISTS candidates(session_id INTEGER PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, data TEXT NOT NULL);")?;
        if db.prepare("SELECT detail FROM facts LIMIT 0").is_err() {
            db.execute_batch("ALTER TABLE facts ADD COLUMN detail TEXT NOT NULL DEFAULT ''")?;
        }
        let mut store = Self(db);
        store.upgrade()?;
        store.keep_one()?;
        Ok(store)
    }

    fn preference(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row("SELECT value FROM preferences WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    /// Önceki sürümde her koltuğa sabit iş ve sağlayıcı yazılıydı. Dağılım artık yöneticinin.
    /// Eski profiller `agents_v1` anahtarında olduğu gibi saklanır.
    fn upgrade(&mut self) -> Result<()> {
        if let Some(saved) = self.preference("company")? {
            if self.preference("live_models")?.is_none() {
                let mut company: Company = serde_json::from_str(&saved)?;
                prefer_free_models(&mut company);
                self.save_company(&company)?;
                self.0
                    .execute("INSERT INTO preferences VALUES('live_models','1')", [])?;
            }
            if self.preference("chains_v3")?.is_none() {
                let mut company = self.company()?;
                if refresh_chains(&mut company) {
                    self.save_company(&company)?;
                }
                self.0
                    .execute("INSERT INTO preferences VALUES('chains_v3','1')", [])?;
            }
            if self.preference("chains_v4")?.is_none() {
                let mut company = self.company()?;
                if drop_unasked_nvidia(&mut company) {
                    self.save_company(&company)?;
                }
                self.0
                    .execute("INSERT INTO preferences VALUES('chains_v4','1')", [])?;
            }
            if self.preference("names_v2")?.is_none() {
                self.forget_old_names()?;
            }
            return Ok(());
        }
        let tx = self.0.transaction()?;
        let old: Option<String> = tx
            .query_row(
                "SELECT value FROM preferences WHERE key='agents'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(old) = old {
            let mut team: Vec<AgentSettings> = serde_json::from_str(&old)?;
            for profile in &mut team {
                *profile = AgentSettings {
                    name: std::mem::take(&mut profile.name),
                    disabled: profile.disabled,
                    ..AgentSettings::default()
                };
            }
            tx.execute(
                "INSERT OR IGNORE INTO preferences VALUES('agents_v1',?1)",
                [&old],
            )?;
            tx.execute(
                "UPDATE preferences SET value=?1 WHERE key='agents'",
                [serde_json::to_string(&team)?],
            )?;
        }
        tx.execute(
            "INSERT INTO preferences VALUES('company',?1)",
            [serde_json::to_string(&Company::default())?],
        )?;
        tx.execute(
            "INSERT INTO preferences VALUES('live_models','1'),('chains_v3','1'),('names_v2','1')",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }
    /// Eski hazır adlar profile yazılmıştı. Silinince yeni hazır adlar görünür, sahibin verdiği adlar kalır.
    fn forget_old_names(&mut self) -> Result<()> {
        const OLD: [&str; 10] = [
            "Ada", "Mira", "Jack", "Selin", "Ela", "Deniz", "Bora", "Leyla", "Ece", "Aras",
        ];
        if self.preference("agents")?.is_some() {
            let mut team = self.saved_profiles()?;
            for (profile, old) in team.iter_mut().zip(OLD) {
                if profile.name.trim() == old {
                    profile.name.clear();
                }
            }
            self.0.execute(
                "UPDATE preferences SET value=?1 WHERE key='agents'",
                [serde_json::to_string(&team)?],
            )?;
        }
        self.0
            .execute("INSERT INTO preferences VALUES('names_v2','1')", [])?;
        Ok(())
    }
    pub fn company(&self) -> Result<Company> {
        let mut company: Company = self
            .preference("company")?
            .map(|data| serde_json::from_str(&data))
            .transpose()?
            .unwrap_or_default();
        company.local = company.local.modern();
        for chain in company.chains.values_mut() {
            *chain = std::mem::take(chain)
                .into_iter()
                .map(Choice::modern)
                .collect();
        }
        Ok(company)
    }
    pub fn pulses(&self) -> Result<HashMap<String, Pulse>> {
        Ok(self
            .preference("model_pulse")?
            .and_then(|data| serde_json::from_str(&data).ok())
            .unwrap_or_default())
    }
    pub fn save_pulses(&self, pulses: &HashMap<String, Pulse>) -> Result<()> {
        self.0.execute(
            "INSERT INTO preferences VALUES('model_pulse',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(pulses)?],
        )?;
        Ok(())
    }
    pub fn save_company(&self, company: &Company) -> Result<()> {
        self.0.execute(
            "INSERT INTO preferences VALUES('company',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(company)?],
        )?;
        Ok(())
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut query = self
            .0
            .prepare("SELECT id,name,folder,(SELECT COUNT(*) FROM sessions WHERE project_id=projects.id) FROM projects ORDER BY touched DESC,id DESC")?;
        Ok(query
            .query_map([], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    folder: r.get(2)?,
                    sessions: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn create(&self, name: &str, folder: &str) -> Result<i64> {
        self.0.execute(
            "INSERT INTO projects(name,folder,touched) VALUES(?1,?2,?3)",
            params![name, folder, now()],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    /// Ofis en az bir projeyle açılır.
    fn keep_one(&self) -> Result<()> {
        if self.projects()?.is_empty() {
            self.create("Yerel Stüdyo", "")?;
        }
        Ok(())
    }
    /// Projeyi, oturumlarını ve adaylarını uygulama kaydından siler. Klasöre dokunmaz.
    pub fn remove(&self, id: i64) -> Result<()> {
        // SQLite boşalan numarayı yeni projeye verebilir. Bağlantı hemen kesilmezse ikisi bulutta karışır.
        self.0.execute(
            "UPDATE cloud SET local=NULL WHERE project IN (SELECT key FROM cloud WHERE kind='project' AND local=?1)",
            [id],
        )?;
        self.0.execute(
            "UPDATE cloud SET local=NULL WHERE kind='project' AND local=?1",
            [id],
        )?;
        self.0.execute("DELETE FROM projects WHERE id=?1", [id])?;
        self.0.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        self.keep_one()
    }
    /// Projenin ve bütün projelerin ortak bilgileri, son yazılan önce.
    pub fn facts(&self, project: i64) -> Result<Vec<Fact>> {
        let mut query = self.0.prepare(
            "SELECT id,project_id IS NULL,text,source,touched,detail FROM facts WHERE project_id=?1 OR project_id IS NULL ORDER BY touched DESC,id DESC",
        )?;
        Ok(query
            .query_map([project], |r| {
                Ok(Fact {
                    id: r.get(0)?,
                    everywhere: r.get(1)?,
                    text: r.get(2)?,
                    source: r.get(3)?,
                    touched: r.get(4)?,
                    detail: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// `old` verilirse o bilgi yenisiyle değişir. Projesi olmayan bilgi her projede geçerlidir.
    pub fn save_fact(
        &self,
        project: Option<i64>,
        old: Option<i64>,
        text: &str,
        source: &str,
    ) -> Result<()> {
        match old {
            Some(id) => self.0.execute(
                "UPDATE facts SET project_id=?2,touched=?3,text=?4,source=?5,detail='' WHERE id=?1",
                params![id, project, now(), text, source],
            )?,
            None => self.0.execute(
                "INSERT INTO facts(project_id,touched,text,source) VALUES(?1,?2,?3,?4)",
                params![project, now(), text, source],
            )?,
        };
        Ok(())
    }
    /// Bilgiyi verilen zamanla yazar. Numarası sıfırsa yeni kayıttır.
    pub fn put_fact(&self, project: Option<i64>, fact: &Fact) -> Result<i64> {
        let id = (fact.id > 0).then_some(fact.id);
        self.0.execute(
            "INSERT INTO facts(id,project_id,touched,text,source,detail) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET project_id=?2,touched=?3,text=?4,source=?5,detail=?6",
            params![
                id,
                project,
                fact.touched,
                fact.text,
                fact.source,
                fact.detail
            ],
        )?;
        Ok(id.unwrap_or_else(|| self.0.last_insert_rowid()))
    }
    pub fn all_facts(&self) -> Result<Vec<(Option<i64>, Fact)>> {
        let mut query = self
            .0
            .prepare("SELECT project_id,id,text,source,touched,detail FROM facts ORDER BY id")?;
        Ok(query
            .query_map([], |r| {
                let project: Option<i64> = r.get(0)?;
                Ok((
                    project,
                    Fact {
                        id: r.get(1)?,
                        everywhere: project.is_none(),
                        text: r.get(2)?,
                        source: r.get(3)?,
                        touched: r.get(4)?,
                        detail: r.get(5)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    // Eşitleme

    pub fn links(&self) -> Result<Vec<Link>> {
        let mut query = self
            .0
            .prepare("SELECT key,kind,local,mark,project FROM cloud")?;
        Ok(query
            .query_map([], |r| {
                Ok(Link {
                    key: r.get(0)?,
                    kind: r.get(1)?,
                    local: r.get(2)?,
                    mark: r.get(3)?,
                    project: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn link(&self, link: &Link) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO cloud(key,kind,local,mark,project) VALUES(?1,?2,?3,?4,?5)",
            params![link.key, link.kind, link.local, link.mark, link.project],
        )?;
        Ok(())
    }
    /// Projenin kaldırılmış kayıtlarını unutur, sonraki eşitlemede yeniden gelirler.
    pub fn unlink(&self, project: &str) -> Result<()> {
        self.0.execute(
            "DELETE FROM cloud WHERE project=?1 AND local IS NULL",
            [project],
        )?;
        Ok(())
    }
    pub fn account(&self) -> Result<Option<String>> {
        self.preference("account")
    }
    /// Başka bir hesaba geçilince eski hesabın bağlantıları silinir.
    pub fn save_account(&self, sealed: Option<&str>, uid: &str) -> Result<()> {
        let Some(sealed) = sealed else {
            self.0
                .execute("DELETE FROM preferences WHERE key='account'", [])?;
            return Ok(());
        };
        if self.preference("account_uid")?.as_deref() != Some(uid) {
            self.0.execute("DELETE FROM cloud", [])?;
            self.set("cloud_cursor", "")?;
            self.set("account_uid", uid)?;
        }
        self.set("account", sealed)
    }
    pub fn cursor(&self) -> Result<String> {
        Ok(self.preference("cloud_cursor")?.unwrap_or_default())
    }
    pub fn save_cursor(&self, cursor: &str) -> Result<()> {
        self.set("cloud_cursor", cursor)
    }
    /// Sohbetler de eşitlensin mi? Yalnızca bu cihazın tercihidir.
    pub fn shares_chats(&self) -> Result<bool> {
        Ok(self.preference("cloud_chats")?.as_deref() != Some("0"))
    }
    pub fn share_chats(&self, on: bool) -> Result<()> {
        self.set("cloud_chats", if on { "1" } else { "0" })
    }
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO preferences VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }
    /// Başka cihazdan gelen proje. Klasörü burada seçilir, açık projenin önüne geçmez.
    pub fn create_quietly(&self, name: &str) -> Result<i64> {
        self.0.execute(
            "INSERT INTO projects(name,folder,touched) VALUES(?1,'',0)",
            [name],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn set_folder(&self, id: i64, folder: &str) -> Result<()> {
        self.0.execute(
            "UPDATE projects SET folder=?2 WHERE id=?1",
            params![id, folder],
        )?;
        Ok(())
    }
    /// Sohbetlerin numarası, projesi ve son değişme anı.
    pub fn chat_times(&self) -> Result<Vec<(i64, i64, i64)>> {
        let mut query = self
            .0
            .prepare("SELECT id,project_id,touched FROM chats ORDER BY id")?;
        Ok(query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn put_chat(&self, project: i64, chat: &Chat, touched: i64) -> Result<i64> {
        let id = (chat.id > 0).then_some(chat.id);
        self.0.execute(
            "INSERT INTO chats(id,project_id,touched,title,data) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(id) DO UPDATE SET project_id=?2,touched=?3,title=?4,data=?5",
            params![
                id,
                project,
                touched,
                chat.title,
                serde_json::to_string(chat)?
            ],
        )?;
        Ok(id.unwrap_or_else(|| self.0.last_insert_rowid()))
    }
    pub fn forget(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM facts WHERE id=?1", [id])?;
        Ok(())
    }
    /// Projenin sohbetleri, son konuşulan önce.
    /// Sohbetlerin numarası, adı ve sabitlenip sabitlenmediği. Sabitlenenler üsttedir.
    pub fn chats(&self, project: i64) -> Result<Vec<(i64, String, bool)>> {
        let mut query = self.0.prepare(
            "SELECT id,title,COALESCE(json_extract(data,'$.starred'),0) AS star FROM chats WHERE project_id=?1 ORDER BY star DESC,touched DESC,id DESC LIMIT 200",
        )?;
        let rows = query.query_map([project], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    /// En son konuşulan sohbet. Sabitlenmiş eski sohbet açılışta öne geçmez.
    pub fn last_chat(&self, project: i64) -> Result<Option<i64>> {
        let sql = "SELECT id FROM chats WHERE project_id=?1 ORDER BY touched DESC,id DESC LIMIT 1";
        Ok(self.0.query_row(sql, [project], |r| r.get(0)).optional()?)
    }
    /// Ek dosyayı kullanan başka sohbet kaldı mı? Dallar aynı dosyayı paylaşır.
    pub fn uses_file(&self, name: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM chats WHERE instr(data,?1)>0)",
            [name],
            |r| r.get(0),
        )?)
    }
    pub fn chat(&self, id: i64) -> Result<Chat> {
        let data: String = self
            .0
            .query_row("SELECT data FROM chats WHERE id=?1", [id], |r| r.get(0))?;
        Ok(Chat {
            id,
            ..serde_json::from_str(&data)?
        })
    }
    /// Yeni sohbet ilk mesajıyla kaydedilir, boş sohbet yer tutmaz.
    pub fn save_chat(&self, project: i64, chat: &mut Chat) -> Result<()> {
        let data = serde_json::to_string(chat)?;
        if chat.id == 0 {
            self.0.execute(
                "INSERT INTO chats(project_id,touched,title,data) VALUES(?1,?2,?3,?4)",
                params![project, now(), chat.title, data],
            )?;
            chat.id = self.0.last_insert_rowid();
        } else {
            self.0.execute(
                "UPDATE chats SET touched=?2,title=?3,data=?4 WHERE id=?1",
                params![chat.id, now(), chat.title, data],
            )?;
        }
        Ok(())
    }
    pub fn delete_chat(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM chats WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn select(&self, id: i64) -> Result<()> {
        self.0.execute(
            "UPDATE projects SET touched=?2 WHERE id=?1",
            params![id, now()],
        )?;
        Ok(())
    }
    pub fn clear(&self, id: i64) -> Result<()> {
        self.0
            .execute("DELETE FROM sessions WHERE project_id=?1", [id])?;
        self.0
            .execute("DELETE FROM chats WHERE project_id=?1", [id])?;
        self.0
            .execute("DELETE FROM meetings WHERE project_id=?1", [id])?;
        self.0.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
    pub fn start(
        &mut self,
        project: i64,
        session: &mut Session,
        candidate: &Candidate,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO sessions(project_id,data) VALUES(?1,'{}')",
            [project],
        )?;
        session.id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE sessions SET data=?2 WHERE id=?1",
            params![session.id, serde_json::to_string(session)?],
        )?;
        save_candidate(&tx, session.id, candidate)?;
        tx.commit()?;
        Ok(())
    }
    pub fn candidate(&self, project: i64, session: i64) -> Result<Candidate> {
        let record:Option<String>=self.0.query_row(
            "SELECT candidates.data FROM candidates JOIN sessions ON sessions.id=candidates.session_id
             WHERE sessions.project_id=?1 AND sessions.id=?2",
            params![project,session], |row| row.get(0)
        ).optional()?;
        Ok(record
            .map(|data| serde_json::from_str(&data))
            .transpose()?
            .unwrap_or_default())
    }
    pub fn history(&self, project: i64) -> Result<Vec<(i64, Session)>> {
        let mut query = self
            .0
            .prepare("SELECT revision,data FROM sessions WHERE project_id=?1 ORDER BY id DESC")?;
        let rows = query.query_map([project], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut result = Vec::new();
        for row in rows {
            let (revision, data) = row?;
            result.push((revision, serde_json::from_str(&data)?));
        }
        Ok(result)
    }
    pub fn commit(
        &mut self,
        project: i64,
        revision: i64,
        session: &Session,
        candidate: Option<&Candidate>,
        call: Option<&str>,
    ) -> Result<bool> {
        let tx = self.0.transaction()?;
        if let Some(call) = call {
            let added = tx.execute("INSERT OR IGNORE INTO deliveries SELECT id,?3 FROM sessions WHERE id=?1 AND project_id=?2", params![session.id,project,call])?;
            if added == 0 {
                return Ok(false);
            }
        }
        let changed = tx.execute("UPDATE sessions SET data=?4,revision=revision+1 WHERE id=?1 AND project_id=?2 AND revision=?3",
            params![session.id,project,revision,serde_json::to_string(session)?])?;
        if changed == 0 {
            return Ok(false);
        }
        if let Some(candidate) = candidate {
            save_candidate(&tx, session.id, candidate)?;
        }
        tx.commit()?;
        Ok(true)
    }
    pub fn settings(&self) -> Result<Vec<AgentSettings>> {
        let mut profiles = self.saved_profiles()?;
        let count = self.preference("roster_size")?;
        if let Some(count) = count {
            profiles.truncate(count.parse::<usize>()?.clamp(Agent::MIN, profiles.len()));
        }
        Ok(profiles)
    }
    pub fn saved_profiles(&self) -> Result<Vec<AgentSettings>> {
        let data = self.preference("agents")?;
        let mut agents: Vec<_> = data
            .map(|value| serde_json::from_str(&value))
            .transpose()?
            .unwrap_or_default();
        let count = if agents.is_empty() {
            5
        } else {
            agents.len().clamp(Agent::MIN, Agent::MAX)
        };
        agents.resize(count, AgentSettings::default());
        for agent in &mut agents {
            let choice = Choice::new(agent.connector, &agent.model).modern();
            (agent.connector, agent.model) = (choice.connector, choice.model);
        }
        Ok(agents)
    }
    pub fn save_settings(&mut self, agents: &[AgentSettings]) -> Result<()> {
        let mut all = self.saved_profiles()?;
        if all.len() < agents.len() {
            all.resize(agents.len(), AgentSettings::default());
        }
        all[..agents.len()].clone_from_slice(agents);
        let tx = self.0.transaction()?;
        tx.execute("INSERT INTO preferences VALUES('agents',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [serde_json::to_string(&all)?])?;
        tx.execute("INSERT INTO preferences VALUES('roster_size',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[agents.len().to_string()])?;
        tx.commit()?;
        Ok(())
    }
}

/// Önceki varsayılanlar ücretli Google modellerini adıyla yazıyordu.
fn prefer_free_models(company: &mut Company) {
    for chain in company.chains.values_mut() {
        let google = |choice: &Choice| {
            choice.connector == Connector::OpenCode && choice.model.starts_with("google/")
        };
        if let Some(at) = chain.iter().position(google) {
            chain.retain(|choice| !google(choice));
            for (n, model) in [NVIDIA, FREE].into_iter().enumerate() {
                chain.insert(at + n, Choice::new(Connector::OpenCode, model));
            }
            // Ücretsiz kota dolunca küçük yerel modele düşmeden önce Codex denenir.
            if !chain
                .iter()
                .any(|choice| choice.connector == Connector::Codex)
            {
                chain.push(Choice::new(Connector::Codex, ""));
            }
        }
    }
}

/// Önceki varsayılan sıralar yenisiyle değişir: çalışanda hızlı Nvidia önde, yedeklerde Antigravity var.
/// Elle değiştirilen kademeye dokunulmaz.
fn refresh_chains(company: &mut Company) -> bool {
    use Connector::{Claude, Codex, OpenCode};
    let fresh = Company::default();
    let mut changed = false;
    for (level, old) in [
        (
            Level::Cto,
            [
                (Claude, "opus"),
                (Codex, ""),
                (OpenCode, NVIDIA),
                (OpenCode, FREE),
            ],
        ),
        (
            Level::Director,
            [
                (Claude, "sonnet"),
                (Codex, ""),
                (OpenCode, NVIDIA),
                (OpenCode, FREE),
            ],
        ),
        (
            Level::Lead,
            [
                (Claude, "sonnet"),
                (OpenCode, NVIDIA),
                (OpenCode, FREE),
                (Codex, ""),
            ],
        ),
        (
            Level::Worker,
            [
                (Claude, "haiku"),
                (OpenCode, NVIDIA),
                (OpenCode, FREE),
                (Codex, ""),
            ],
        ),
    ] {
        let old = old.map(|(connector, model)| Choice::new(connector, model));
        if company
            .chains
            .get(&level)
            .is_some_and(|chain| *chain == old)
        {
            company.chains.insert(level, fresh.chains[&level].clone());
            changed = true;
            if level == Level::Worker {
                company.spread = fresh.spread;
            }
        }
    }
    changed
}

/// Nvidia eskiden kendiliğinden listelere yazılıyordu. Sırası hâlâ o günkü gibi duran listeden çıkar.
/// Sahibinin düzenlediği listeye ve adıyla seçtiği Nvidia modeline dokunulmaz.
fn drop_unasked_nvidia(company: &mut Company) -> bool {
    use Connector::{Antigravity, Claude, Codex, OpenCode};
    let (claude, codex, agy) = ((Claude, ""), (Codex, ""), (Antigravity, ""));
    let (nvidia, free, local) = ((OpenCode, NVIDIA), (OpenCode, FREE), (OpenCode, LOCAL));
    let slots = |list: &[(Connector, &str)]| -> Vec<String> {
        list.iter()
            .map(|(connector, model)| Choice::new(*connector, model).slot().to_owned())
            .collect()
    };
    let same = |chain: &[Choice], old: &[(Connector, &str)]| {
        chain.iter().any(|choice| choice.model == NVIDIA)
            && chain.iter().map(Choice::slot).eq(slots(old).iter())
    };
    let mut changed = false;
    if same(&company.chat, &[claude, codex, agy, nvidia, free, local]) {
        company.chat.retain(|choice| choice.model != NVIDIA);
        changed = true;
    }
    let worker = [nvidia, free, agy, claude, codex];
    for (level, old) in [
        (Level::Cto, [claude, codex, agy, nvidia, free]),
        (Level::Director, [claude, codex, agy, nvidia, free]),
        (Level::Lead, [claude, agy, nvidia, free, codex]),
        (Level::Worker, worker),
    ] {
        let Some(chain) = company.chains.get_mut(&level) else {
            continue;
        };
        if !same(chain, &old) {
            continue;
        }
        chain.retain(|choice| choice.model != NVIDIA);
        if level == Level::Worker {
            // Kotası çabuk dolan ücretsiz modeller sona, hızlı hesaplar başa geçer.
            chain.sort_by_key(|choice| match choice.connector {
                Claude => 0,
                Codex => 1,
                Antigravity => 2,
                _ => 3,
            });
        }
        changed = true;
    }
    changed
}

fn save_candidate(db: &Connection, session: i64, candidate: &Candidate) -> Result<()> {
    // Boş klasörde yazılan yeni dosyaların eski hâli yoktur, onlar da saklanır.
    if candidate.files.is_empty() && candidate.original.is_empty() && candidate.revised.is_empty() {
        db.execute("DELETE FROM candidates WHERE session_id=?1", [session])?;
    } else {
        db.execute(
            "INSERT INTO candidates(session_id,data) VALUES(?1,?2) ON CONFLICT(session_id) DO UPDATE SET data=excluded.data",
            params![session,serde_json::to_string(candidate)?],
        )?;
    }
    Ok(())
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Stage;

    #[test]
    fn project_scope_revision_and_delivery_are_atomic() -> Result<()> {
        let mut memory = Memory::open(Path::new(":memory:"))?;
        let a = memory.create("A", "")?;
        let b = memory.create("B", "")?;
        let mut session = Session {
            goal: "Karar".into(),
            stage: Stage::Meeting,
            ..Session::default()
        };
        memory.start(a, &mut session, &Candidate::default())?;
        session.message(None, "Not", "İlk kayıt");
        assert!(!memory.commit(b, 0, &session, None, Some("first"))?);
        assert!(memory.commit(a, 0, &session, None, Some("first"))?);
        session.message(None, "Not", "Çift teslim");
        assert!(!memory.commit(a, 1, &session, None, Some("first"))?);
        assert!(!memory.commit(a, 0, &session, None, Some("late"))?);
        assert!(memory.history(b)?.is_empty());
        let history = memory.history(a)?;
        assert_eq!(history[0].1.messages.len(), 1);
        assert!(memory.commit(a, 1, &session, None, Some("late"))?);
        memory.clear(b)?;
        assert_eq!(memory.history(a)?.len(), 1);
        Ok(())
    }

    #[test]
    fn paid_google_defaults_become_live_free_choices() {
        let mut company = Company::default();
        let chain = vec![
            Choice::new(Connector::Claude, "haiku"),
            Choice::new(Connector::OpenCode, "google/gemini-3.5-flash-lite"),
        ];
        company.chains.insert(crate::model::Level::Worker, chain);
        prefer_free_models(&mut company);
        let models: Vec<_> = company.chains[&crate::model::Level::Worker]
            .iter()
            .map(|c| c.model.as_str())
            .collect();
        assert_eq!(models, ["haiku", NVIDIA, FREE, ""]);
    }

    #[test]
    fn only_untouched_orders_are_refreshed() {
        let mut company = Company::default();
        let own = vec![Choice::new(Connector::Claude, "haiku")];
        company.chains.insert(Level::Worker, own.clone());
        assert!(!refresh_chains(&mut company));
        assert_eq!(company.chains[&Level::Worker], own);
        let old = [
            (Connector::Claude, "haiku"),
            (Connector::OpenCode, NVIDIA),
            (Connector::OpenCode, FREE),
            (Connector::Codex, ""),
        ];
        let old = old.map(|(connector, model)| Choice::new(connector, model));
        company.chains.insert(Level::Worker, old.to_vec());
        company.spread = true;
        assert!(refresh_chains(&mut company));
        assert_eq!(company, Company::default());
    }

    #[test]
    fn nvidia_leaves_only_the_lists_nobody_edited() {
        let list = |items: &[(Connector, &str)]| -> Vec<Choice> {
            let items = items.iter();
            items.map(|(c, model)| Choice::new(*c, model)).collect()
        };
        use Connector::{Antigravity, Claude, Codex, OpenCode};
        let mut company = Company::default();
        let mut old = vec![(Claude, "opus"), (Codex, ""), (Antigravity, "")];
        old.extend([(OpenCode, NVIDIA), (OpenCode, FREE)]);
        company.chains.insert(Level::Cto, list(&old));
        old[0].1 = "sonnet";
        company.chains.insert(Level::Director, list(&old));
        old.push((OpenCode, LOCAL));
        old[0].1 = "opus";
        company.chat = list(&old);
        let worker = [
            (OpenCode, NVIDIA),
            (OpenCode, FREE),
            (Antigravity, ""),
            (Claude, "haiku"),
            (Codex, ""),
        ];
        company.chains.insert(Level::Worker, list(&worker));
        assert!(drop_unasked_nvidia(&mut company));
        assert_eq!(company, Company::default());
        assert!(!drop_unasked_nvidia(&mut company));
        // Elle kurulan sıra ve adıyla seçilen model kalır.
        let own = list(&[(OpenCode, NVIDIA), (Claude, "haiku")]);
        company.chains.insert(Level::Worker, own.clone());
        company.chat = list(&[(OpenCode, "nvidia/x/super")]);
        assert!(!drop_unasked_nvidia(&mut company));
        assert_eq!(company.chains[&Level::Worker], own);
    }

    #[test]
    fn old_fixed_jobs_are_archived_and_not_sent_to_agents() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("office.sqlite3");
        drop(Memory::open(&path)?);
        let raw = Connection::open(&path)?;
        raw.execute("DELETE FROM preferences", [])?;
        raw.execute(
            "INSERT INTO preferences VALUES('agents',?1)",
            [r#"[{"name":"Jack","instruction":"Android bildirim izinleri","connector":"OpenCode","role":"Quality","cost":1},{}]"#],
        )?;
        drop(raw);
        let memory = Memory::open(&path)?;
        let team = memory.settings()?;
        assert_eq!(team[0].name, "Jack");
        assert!(team[0].instruction.is_empty());
        assert!(
            memory
                .preference("agents_v1")?
                .is_some_and(|old| old.contains("Android"))
        );
        Ok(())
    }
}
