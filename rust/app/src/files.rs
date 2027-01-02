//! Files: text that is edited here, and anything else as an attachment. A record holds its whole path; a folder is
//! there because files are in it, or because of a marker whose path ends in "/" (web/src/files.ts, doc-paths.ts).
use crate::{
    code::{Code, CodeBar, use_pen},
    comments::Comments,
    history::History,
    home::{Screen, use_add},
    house::stock::{finds, sort_key, space},
    language::{self, either, t, with, with_two},
    opened::OpenedFile,
    pictures::{ending, mime, upload_failed},
    plan::{dates::parse, items::words},
    platform,
    rich::{Bar, RichText, use_hand},
    session::Account,
    sharing::roles,
    ui::{Ask, Choice, Empty, Field, FormFoot, Icon, Line, Sheet, icon},
};
use dioxus::{core::spawn_forever, prelude::*};
use reminote_client::{Doc, Error, Place, files::File, merge::merge_record, sync::Role};
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};

/// As much text as a record may hold.
const TEXT: usize = 900 * 1024;

// Paths

pub fn tidy(path: &str) -> String {
    let parts: Vec<&str> = path
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !matches!(*p, "" | "." | ".."))
        .collect();
    let folder = path.trim_end().ends_with(['/', '\\']) && !parts.is_empty();
    parts.join("/") + if folder { "/" } else { "" }
}
pub fn base(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
}
pub fn parent(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit_once('/')
        .map_or("", |p| p.0)
}
pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.into()
    } else {
        format!("{folder}/{name}")
    }
}
/// The folder itself or anything inside it; "" holds everything.
fn within(path: &str, folder: &str) -> bool {
    folder.is_empty()
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}
/// `path` when its folder `from` becomes `to`.
fn rebase(path: &str, from: &str, to: &str) -> String {
    match path.strip_prefix(from) {
        Some(rest) if within(path, from) => format!("{to}{rest}"),
        _ => path.into(),
    }
}
fn is_name(name: &str) -> bool {
    let n = name.trim();
    !matches!(n, "" | "." | "..")
        && n.chars().count() <= 200
        && !n.contains(|c: char| c == '/' || c == '\\' || c.is_control())
}
/// `name`, or "name (2).ext" and so on, whichever is free.
pub fn free(name: &str, taken: &BTreeSet<String>) -> String {
    let (stem, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let plain = stem
        .rsplit_once(" (")
        .filter(|(_, n)| {
            n.strip_suffix(')')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map_or(stem, |s| s.0);
    std::iter::once(name.to_owned())
        .chain((2..).map(|n| format!("{plain} ({n}){ending}")))
        .find(|n| !taken.contains(n))
        .unwrap_or_default()
}
pub fn names_in(docs: &[Doc], folder: &str) -> BTreeSet<String> {
    let inside = |d: &Doc| {
        let path = tidy(words(d, "path"));
        let rest = if folder.is_empty() {
            path.as_str()
        } else {
            path.strip_prefix(folder)?.strip_prefix('/')?
        };
        rest.split('/')
            .next()
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
    };
    docs.iter().filter_map(inside).collect()
}
fn folders(docs: &[Doc]) -> BTreeSet<String> {
    let mut all = BTreeSet::from([String::new()]);
    for d in docs {
        let path = tidy(words(d, "path"));
        let mut at = if path.ends_with('/') {
            path.trim_end_matches('/')
        } else {
            parent(&path)
        };
        while !at.is_empty() && all.insert(at.into()) {
            at = parent(at);
        }
    }
    all
}
/// What an editor of the web client opens: it is told apart by this.
fn format(name: &str) -> Option<String> {
    Some(ending(name)).filter(|e| matches!(e.as_str(), "pdf" | "docx" | "xlsx" | "pptx"))
}
pub fn attachment(d: &Doc) -> Option<String> {
    d.get("attachment")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

// What can be done

/// Whether files can be changed there. In a space of shared files that is for those with the role to.
fn writes(account: Account, scope: &Option<String>) -> bool {
    scope.as_ref().is_none_or(|id| {
        account
            .client()
            .spaces()
            .iter()
            .any(|s| s.id == *id && s.takes("docs") && s.role.is_none_or(|role| role == Role::Edit))
    })
}

pub fn inside(account: Account, scope: &Option<String>) -> Vec<Doc> {
    account
        .client()
        .records("docs")
        .into_iter()
        .filter(|d| space(d) == *scope && !tidy(words(d, "path")).is_empty())
        .collect()
}
/// A file, or a folder with everything in it.
#[derive(Clone, Debug, PartialEq)]
struct Thing {
    scope: Option<String>,
    path: String,
    /// None for a folder.
    id: Option<String>,
}
impl Thing {
    fn records(&self, account: Account) -> Vec<Doc> {
        let mut all = inside(account, &self.scope);
        all.retain(|d| match &self.id {
            Some(id) => words(d, "id") == id,
            None => within(&tidy(words(d, "path")), &self.path),
        });
        all
    }
    fn moved(&self, d: &Doc, to: &str) -> String {
        if self.id.is_some() {
            to.into()
        } else {
            rebase(&tidy(words(d, "path")), &self.path, to)
        }
    }
    /// Moves or renames it to `to`, a whole path in `scope`.
    async fn relocate(
        self,
        account: Account,
        scope: Option<String>,
        to: String,
    ) -> Result<(), Error> {
        let (client, place) = (account.client(), Place::from(scope.clone()));
        let mut list = self.records(account);
        if scope != self.scope {
            // The name alone would leave the others there without the contents or their key.
            for d in &mut list {
                if let Some(id) = attachment(d) {
                    let file = client
                        .download(&id, &self.scope.clone().into())
                        .await?
                        .ok_or(Error::Locked)?;
                    let id = client
                        .upload(&file.meta.name, &file.meta.mime, &file.bytes, &place)
                        .await?;
                    d.insert("attachment".into(), id.into());
                }
            }
        }
        for mut d in list {
            let path = self.moved(&d, &to);
            d.insert("path".into(), path.into());
            client.save("docs", d, &place)?;
        }
        account.sync(false).await;
        Ok(())
    }
    /// Copies it into a space of its own for `email`, or asks them into the one it is in when that is such a space.
    async fn share(self, account: Account, email: String, role: String) -> Result<(), Error> {
        let client = account.client();
        let there = self.file_space(account);
        let id = match &there {
            Some(id) => id.clone(),
            None => client.create_file_space().await?,
        };
        let sent = async {
            if there.is_none() {
                for mut d in self.records(account) {
                    if let Some(file) = attachment(&d) {
                        let from = self.scope.clone().into();
                        let f = client.download(&file, &from).await?.ok_or(Error::Locked)?;
                        let to = Place::Space(id.clone());
                        let new = client.upload(&f.meta.name, &f.meta.mime, &f.bytes, &to);
                        d.insert("attachment".into(), new.await?.into());
                    }
                    d.insert("path".into(), self.moved(&d, base(&self.path)).into());
                    for key in ["id", "created_at", "updated_at", "_space"] {
                        d.remove(key);
                    }
                    client.save("docs", d, &Place::Space(id.clone()))?;
                }
                account.sync(false).await;
            }
            client.invite(&id, &email, &role).await
        };
        let sent = sent.await;
        if sent.is_err() && there.is_none() {
            // Nobody was asked in: half a copy is of no use.
            let _ = client.delete_space(&id).await;
        }
        sent
    }
    /// The space of shared files it is in, when it is one.
    fn file_space(&self, account: Account) -> Option<String> {
        let id = self.scope.as_ref()?;
        let spaces = account.client().spaces();
        spaces
            .iter()
            .find(|s| s.id == *id && s.role.is_some())
            .map(|s| s.id.clone())
    }
    fn copy(&self, account: Account) {
        let here = inside(account, &self.scope);
        let to = join(
            parent(&self.path),
            &free(base(&self.path), &names_in(&here, parent(&self.path))),
        );
        for d in self.records(account) {
            let mut fresh = d.clone();
            for key in ["id", "created_at", "updated_at"] {
                fresh.remove(key);
            }
            fresh.insert("path".into(), self.moved(&d, &to).into());
            account.put_in("docs", fresh, self.scope.clone());
        }
    }
}
/// A space of shared files has no name the server could not read: it goes by what is in it.
pub fn space_name(account: Account, id: &str, name: &str) -> String {
    let docs = inside(account, &Some(id.to_owned()));
    let first = docs.iter().map(|d| tidy(words(d, "path"))).min();
    first
        .and_then(|p| p.split('/').next().map(str::to_owned))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| name.to_owned())
}
pub async fn bytes_of(account: Account, d: &Doc) -> Option<File> {
    account
        .client()
        .download(&attachment(d)?, &space(d).into())
        .await
        .ok()
        .flatten()
}
pub fn save_outside(account: Account, d: Doc) {
    // The menu it was chosen from is gone by then.
    spawn_forever(async move {
        let name = base(words(&d, "path")).to_owned();
        let bytes = if attachment(&d).is_some() {
            match bytes_of(account, &d).await {
                Some(file) => file.bytes,
                None => {
                    return account.say(t(
                        "attachments.ek_acilamadi_henuz_telefondan_yuklenmemis_olabilir",
                    ));
                }
            }
        } else {
            words(&d, "content").as_bytes().to_vec()
        };
        match platform::offer(&name, mime(&name), bytes).await {
            Ok(true) => account.say(t("trash.dosya_kaydedildi")),
            Ok(false) => {}
            Err(_) => account.say(t("trash.disa_aktarilamadi")),
        }
    });
}
/// None when the bytes are no text, or too much of it.
fn as_text(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8(bytes.to_vec()).ok()?;
    (bytes.len() <= TEXT && !text.contains('\0'))
        .then(|| text.trim_start_matches('\u{feff}').to_owned())
}
#[derive(Clone, PartialEq)]
enum Over {
    NewFile,
    NewFolder,
    Menu(Thing),
    Rename(Thing),
    Move(Thing),
    Delete(Thing),
    History(Thing),
    Share(Thing),
}
/// A line of the tree: a folder, and whether it is open, or a file.
enum Row {
    Folder(String, bool),
    File(Doc),
}
/// What is in a folder and in the open ones below it, folders first.
fn branch(
    docs: &[Doc],
    all: &BTreeSet<String>,
    open: &BTreeSet<String>,
    at: &str,
    depth: usize,
    rows: &mut Vec<(usize, Row)>,
) {
    let mut dirs: Vec<&String> = all
        .iter()
        .filter(|f| !f.is_empty() && parent(f) == at)
        .collect();
    dirs.sort_by_cached_key(|f| sort_key(base(f)));
    for f in dirs {
        let is_open = open.contains(f);
        rows.push((depth, Row::Folder(f.clone(), is_open)));
        if is_open {
            branch(docs, all, open, f, depth + 1, rows);
        }
    }
    let here = |d: &&Doc| {
        let path = words(d, "path");
        !path.ends_with('/') && parent(&tidy(path)) == at
    };
    let mut files: Vec<&Doc> = docs.iter().filter(here).collect();
    files.sort_by_cached_key(|d| sort_key(base(words(d, "path"))));
    rows.extend(files.into_iter().map(|d| (depth, Row::File(d.clone()))));
}
#[component]
pub fn Files() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let client = account.records();
    let mut scope = use_signal(|| account.place("docs"));
    let mut folder = use_signal(String::new);
    let mut unfolded = use_signal(BTreeSet::<String>::new);
    let query = use_context::<Screen>().query;
    let mut over = use_signal(|| None::<Over>);
    let mut busy = use_signal(|| false);
    let spaces: Vec<_> = client
        .spaces()
        .into_iter()
        .filter(|s| s.shares("docs"))
        .collect();
    let here = scope().filter(|s| spaces.iter().any(|x| x.id == *s));
    let editable = writes(account, &here);
    use_add(move || over.set(Some(Over::NewFile)));
    let docs = inside(account, &here);
    let all = folders(&docs);
    let at = if all.contains(&folder()) {
        folder()
    } else {
        String::new()
    };
    let searching = !query().trim().is_empty();
    // Everything as a tree, or what was found in one list.
    let mut rows: Vec<(usize, Row)> = Vec::new();
    if searching {
        let mut files: Vec<Doc> = docs
            .iter()
            .filter(|d| !words(d, "path").ends_with('/') && finds(&query(), words(d, "path")))
            .cloned()
            .collect();
        files.sort_by_cached_key(|d| sort_key(base(words(d, "path"))));
        rows.extend(files.into_iter().map(|d| (0, Row::File(d))));
    } else {
        branch(&docs, &all, &unfolded.read(), "", 0, &mut rows);
    }
    let upload = {
        let (here, at) = (here.clone(), at.clone());
        move |_| {
            let (here, at) = (here.clone(), at.clone());
            async move {
                let mut done = 0;
                for (name, bytes) in platform::pick(&[], true).await {
                    busy.set(true);
                    let name = free(
                        &name.replace(['/', '\\'], "_"),
                        &names_in(&inside(account, &here), &at),
                    );
                    let mut d = json!({"path": join(&at, &name), "content": ""})
                        .as_object()
                        .cloned()
                        .unwrap_or_default();
                    match as_text(&bytes).filter(|_| format(&name).is_none()) {
                        Some(text) => drop(d.insert("content".into(), text.into())),
                        None => match account
                            .client()
                            .upload(&name, mime(&name), &bytes, &here.clone().into())
                            .await
                        {
                            Ok(id) => {
                                d.insert("attachment".into(), id.into());
                                if let Some(format) = format(&name) {
                                    d.insert("format".into(), format.into());
                                }
                            }
                            Err(e) => {
                                account.say(upload_failed(&e));
                                continue;
                            }
                        },
                    }
                    done += usize::from(account.put_in("docs", d, here.clone()));
                }
                busy.set(false);
                if done > 0 {
                    account.say(with("files.yuklendi", done));
                }
            }
        }
    };
    let count = |f: &str| {
        docs.iter()
            .filter(|d| !words(d, "path").ends_with('/') && within(&tidy(words(d, "path")), f))
            .count()
    };
    let thing = |path: String, id: Option<String>| Thing {
        scope: here.clone(),
        path,
        id,
    };
    let opened = (screen.file)().filter(|id| account.client().record("docs", id).is_some());
    // A text is written in beside the tree; everything else opens over the page.
    let text = opened
        .as_ref()
        .and_then(|id| account.client().record("docs", id))
        .is_some_and(|d| attachment(&d).is_none());
    rsx! {
        if !spaces.is_empty() {
            div { class: "chips",
                button { class: if here.is_none() { "chip on" } else { "chip" }, onclick: move |_| { scope.set(None); folder.set(String::new()) }, Icon { d: icon::LOCK } " " {t("places.kisisel")} }
                for s in spaces.clone() { button { key: "{s.id}", class: if here.as_ref() == Some(&s.id) { "chip on" } else { "chip" }, onclick: move |_| { scope.set(Some(s.id.clone())); folder.set(String::new()) }, Icon { d: if s.role.is_some() { icon::FILE } else { icon::USERS } } " " {if s.role.is_some() { space_name(account, &s.id, &s.name) } else { s.name.clone() }} } }
            }
        }
        div { class: "page-head",
            if editable {
                button { class: "btn small", onclick: move |_| over.set(Some(Over::NewFolder)), Icon { d: icon::FOLDER_PLUS } {t("files.yeni_klasor")} }
                button { class: "btn small", disabled: busy(), onclick: upload, Icon { d: icon::UPLOAD } {if busy() { t("files.yukleniyor") } else { t("files.dosya_yukle") }} }
                button { class: "btn small", onclick: move |_| over.set(Some(Over::NewFile)), Icon { d: icon::FILE_PLUS } {t("files.yeni_dosya")} }
            }
        }
        div { class: "explorer",
            div { class: "list file-tree",
                if !at.is_empty() && !searching { button { class: "link crumb", title: t("files.yeni_dosya"), onclick: move |_| folder.set(String::new()), Icon { d: icon::BACK } {t("nav.dosyalar")} " / " {at.replace('/', " / ")} } }
                if rows.is_empty() { Empty { d: icon::FOLDER, text: t(if searching { "notes.eslesen_not_yok" } else { "files.bulut_bos" }) } }
                for (depth, row) in rows {
                    {
                        let (path, id, is_open) = match &row {
                            Row::Folder(f, is_open) => (f.clone(), None, *is_open),
                            Row::File(d) => (tidy(words(d, "path")), Some(words(d, "id").to_owned()), false),
                        };
                        let name = if searching { path.clone() } else { base(&path).to_owned() };
                        let (sign, small) = match &row {
                            Row::Folder(f, _) => (icon::FOLDER, count(f).to_string()),
                            Row::File(d) => (if attachment(d).is_some() { icon::CLIP } else { icon::FILE }, parse(words(d, "updated_at")).map(|at| language::short_day(at.date_naive())).unwrap_or_default()),
                        };
                        let on = if id.is_some() { id == opened } else { path == at };
                        let item = thing(path.clone(), id.clone());
                        let menu = { let item = item.clone(); move |e: MouseEvent| { e.prevent_default(); over.set(Some(Over::Menu(item.clone()))) } };
                        let key = id.clone().unwrap_or_else(|| format!("/{path}"));
                        rsx! {
                            div { key: "{key}", class: if on { "item on" } else { "item" }, style: "padding-left:{8 + depth * 18}px", oncontextmenu: menu,
                                button { class: "link grow file-row", aria_expanded: id.is_none().then_some(is_open), onclick: move |_| match id.clone() {
                                        Some(id) => screen.file.set(Some(id)),
                                        // What is made next goes into the folder that was pressed last.
                                        None => {
                                            folder.set(if is_open { parent(&path).to_owned() } else { path.clone() });
                                            let mut all = unfolded.write();
                                            if !all.remove(&path) { all.insert(path.clone()); }
                                        }
                                    },
                                    span { class: if is_open { "twist open" } else { "twist" }, if matches!(row, Row::Folder(..)) { Icon { d: icon::CHEVRON } } }
                                    Icon { d: sign } span { class: "name", "{name}" } small { class: "muted", "{small}" }
                                }
                                button { class: "icon-btn", aria_label: format!("{}: {name}", t("budgets.duzenle")), onclick: move |_| over.set(Some(Over::Menu(item.clone()))), Icon { d: icon::MORE } }
                            }
                        }
                    }
                }
            }
            div { class: if text { "file-pane text" } else { "file-pane" },
                if let Some(id) = opened { OpenFile { key: "{id}", id, onclose: move |_| screen.file.set(None) } }
                if !text { div { class: "file-none", Icon { d: icon::FILE } p { {either("Açmak için bir dosya seçin.", "Choose a file to open.")} } if editable { button { class: "btn primary", onclick: move |_| over.set(Some(Over::NewFile)), Icon { d: icon::FILE_PLUS } {t("files.yeni_dosya")} } } } }
            }
        }
        match over() {
            Some(Over::NewFile | Over::NewFolder) => rsx! { Naming { title: t(if over() == Some(Over::NewFile) { "files.yeni_dosya" } else { "files.yeni_klasor" }), start: String::new(), taken: names_in(&docs, &at), onclose: move |_| over.set(None), onname: {
                let (is_file, at, here) = (over() == Some(Over::NewFile), at.clone(), here.clone());
                move |name: String| {
                    let path = join(&at, &name) + if is_file { "" } else { "/" };
                    let d = json!({"path": path, "content": ""}).as_object().cloned().unwrap_or_default();
                    let made = account.save_as("docs", d, &here.clone().into());
                    if is_file { screen.file.set(made) }
                }
            } } },
            Some(Over::Rename(thing)) => rsx! { Naming { title: t("files.yeniden_adlandir"), start: base(&thing.path).to_owned(), taken: names_in(&docs, parent(&thing.path)), onclose: move |_| over.set(None), onname: move |name: String| { let thing = thing.clone(); let to = join(parent(&thing.path), &name); let scope = thing.scope.clone(); account.attempt(thing.relocate(account, scope, to)) } } },
            Some(Over::Menu(thing)) => rsx! { Menu { thing, editable, onclose: move |_| over.set(None), onchoose: move |next| over.set(Some(next)) } },
            Some(Over::Move(thing)) => rsx! { MoveTo { thing, onclose: move |_| over.set(None) } },
            Some(Over::Share(thing)) => rsx! { Share { thing, onclose: move |_| over.set(None) } },
            Some(Over::History(thing)) => rsx! { Versions { thing, onclose: move |_| over.set(None) } },
            Some(Over::Delete(thing)) => rsx! { Ask {
                text: if thing.id.is_some() { with("files.silinsin_mi", base(&thing.path)) } else { with_two("files.klasor_silinsin_mi", base(&thing.path), count(&thing.path)) },
                yes: t("notes.sil"), onanswer: move |yes| { over.set(None); if yes { for d in thing.records(account) { account.remove("docs", words(&d, "id")) } } } } },
            None => rsx! {},
        }
    }
}
#[component]
fn Naming(
    title: String,
    start: String,
    taken: BTreeSet<String>,
    onname: EventHandler<String>,
    onclose: EventHandler<()>,
) -> Element {
    let mut name = use_signal(|| start.clone());
    let now = name().trim().to_owned();
    let there = now != start && taken.contains(&now);
    // Looked at when it is asked for: Enter can come before the last letter was drawn.
    let save = use_callback(move |()| {
        let now = name.peek().trim().to_owned();
        if !is_name(&now) || (now != start && taken.contains(&now)) {
            return;
        }
        if now != start {
            onname(now);
        }
        onclose(());
    });
    rsx! {
        Sheet { title, onclose,
            label { class: if there { "field bad" } else { "field" }, {t("files.dosya_adi")} Line { value: name(), hint: "", first: true, oninput: move |v| name.set(v), onenter: save } }
            if there { p { class: "error", role: "alert", {t("files.ayni_ad_var")} } }
            else if !now.is_empty() && !is_name(&now) { p { class: "error", role: "alert", {t("files.gecersiz_ad")} } }
            FormFoot { bad: there || !is_name(&now), onsave: save, onclose }
        }
    }
}
#[component]
fn Menu(
    thing: Thing,
    editable: bool,
    onchoose: EventHandler<Over>,
    onclose: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let record = thing
        .id
        .as_ref()
        .and_then(|id| account.client().record("docs", id));
    // Into a space of shared files only its owner asks people.
    let may_share = thing.file_space(account).is_none_or(|id| {
        let client = account.client();
        client
            .listed()
            .0
            .iter()
            .any(|s| s.id == id && client.uid().is_ok_and(|me| me == s.owner))
    });
    let attached = record.as_ref().is_some_and(|d| attachment(d).is_some());
    let replace = {
        let record = record.clone();
        move |_| {
            let Some(mut d) = record.clone() else { return };
            spawn_forever(async move {
                let Some((name, bytes)) = platform::pick(&[], false).await.pop() else {
                    return;
                };
                if ending(&name) != ending(words(&d, "path")) {
                    return account.say(t("files.gecersiz_ad"));
                }
                match account
                    .client()
                    .upload(
                        base(words(&d, "path")),
                        mime(&name),
                        &bytes,
                        &space(&d).into(),
                    )
                    .await
                {
                    Ok(id) => {
                        d.insert("attachment".into(), id.into());
                        account.put("docs", d);
                    }
                    Err(e) => account.say(upload_failed(&e)),
                }
            });
            onclose(());
        }
    };
    let go = |over: Over| move |_| onchoose(over.clone());
    rsx! {
        Sheet { title: base(&thing.path).to_owned(), onclose,
            div { class: "found",
                if let Some(d) = record {
                    button { class: "found-row", onclick: move |_| { save_outside(account, d.clone()); onclose(()) }, Icon { d: icon::DOWNLOAD } {t("files.indir")} }
                    button { class: "found-row", onclick: go(Over::History(thing.clone())), Icon { d: icon::HISTORY } {t("notes.duzenleme_gecmisi")} }
                }
                if may_share { button { class: "found-row", onclick: go(Over::Share(thing.clone())), Icon { d: icon::USERS } {t("files.sifreli_kopya_paylas")} } }
                if editable {
                    if attached { button { class: "found-row", onclick: replace, Icon { d: icon::UPLOAD } {t("files.yeni_surum_yukle")} } }
                    button { class: "found-row", onclick: go(Over::Rename(thing.clone())), Icon { d: icon::EDIT } {t("files.yeniden_adlandir")} }
                    button { class: "found-row", onclick: go(Over::Move(thing.clone())), Icon { d: icon::FOLDER } {t("files.tasi")} }
                    button { class: "found-row", onclick: { let thing = thing.clone(); move |_| { thing.copy(account); onclose(()) } }, Icon { d: icon::COPY } {t("files.cogalt")} }
                    button { class: "found-row danger", onclick: go(Over::Delete(thing.clone())), Icon { d: icon::TRASH } {t("notes.sil")} }
                }
            }
        }
    }
}
#[component]
fn Share(thing: Thing, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let email = use_signal(String::new);
    let mut role = use_signal(|| "view".to_owned());
    let there = thing.file_space(account);
    let to = email().trim().to_lowercase();
    let member = there.as_ref().is_some_and(|id| {
        let (spaces, _) = account.client().listed();
        spaces
            .iter()
            .any(|s| s.id == *id && (s.member_emails.contains(&to) || s.invited.contains(&to)))
    });
    let bad = to
        .split_once('@')
        .is_none_or(|(a, b)| a.is_empty() || !b.contains('.'));
    let send = {
        let (thing, to) = (thing.clone(), to.clone());
        move |_| {
            let (thing, to, role) = (thing.clone(), to.clone(), role());
            account.say(t("files.yukleniyor"));
            account.attempt(async move {
                thing.share(account, to.clone(), role).await?;
                account.say(with("sharing.davet_gonderildi", to));
                Ok(())
            });
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t("files.sifreli_kopya_paylas"), onclose,
            p { b { {base(&thing.path)} } }
            p { class: "muted", {t(if there.is_some() { "files.paylasim_tum_alan" } else { "files.paylasim_ayri_kopya" })} }
            Field { label: t("sharing.e_posta_ile_davet_et"), value: email }
            Choice { label: t("files.erisim"), value: role(), options: roles(), onchoose: move |r| role.set(r) }
            if member { p { class: "error", role: "alert", {t("files.zaten_uye")} } }
            div { class: "row foot", span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", disabled: bad || member, onclick: send, {t("sharing.davet_et")} }
            }
        }
    }
}
/// Every folder of every place, as a list to choose from.
#[component]
fn MoveTo(thing: Thing, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let client = account.client();
    let places = std::iter::once((None, t("places.kisisel"))).chain(
        client
            .spaces()
            .into_iter()
            .filter(|s| writes(account, &Some(s.id.clone())))
            .map(|s| (Some(s.id), s.name)),
    );
    let mut options = vec![];
    for (scope, name) in places {
        for folder in folders(&inside(account, &scope)) {
            let itself = thing.scope == scope
                && (folder == parent(&thing.path)
                    || (thing.id.is_none() && within(&folder, &thing.path)));
            if !itself {
                options.push((
                    scope.clone(),
                    folder.clone(),
                    if folder.is_empty() {
                        name.clone()
                    } else {
                        format!("{name} / {}", folder.replace('/', " / "))
                    },
                ));
            }
        }
    }
    rsx! {
        Sheet { title: t("files.nereye_tasinsin"), onclose,
            div { class: "found",
                for (scope, folder, name) in options {
                    button { key: "{name}", class: "found-row", onclick: { let thing = thing.clone(); move |_| {
                        let to = join(&folder, &free(base(&thing.path), &names_in(&inside(account, &scope), &folder)));
                        account.attempt(thing.clone().relocate(account, scope.clone(), to));
                        onclose(());
                    } }, Icon { d: icon::FOLDER } "{name}" }
                }
            }
        }
    }
}
#[component]
fn Versions(thing: Thing, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let id = thing.id.clone().unwrap_or_default();
    let back = {
        let id = id.clone();
        move |was: Doc| {
            let Some(mut d) = account.client().record("docs", &id) else {
                return;
            };
            if attachment(&d).is_some() != attachment(&was).is_some() {
                return;
            }
            for key in ["content", "attachment", "format", "language"] {
                match was.get(key) {
                    Some(v) => drop(d.insert(key.into(), v.clone())),
                    None => drop(d.remove(key)),
                }
            }
            account.put("docs", d);
        }
    };
    rsx! { History { coll: "docs", id, space: thing.scope.clone(), onrestore: back, onclose } }
}
#[component]
fn OpenFile(id: String, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let start = use_hook(|| account.client().record("docs", &id).unwrap_or_default());
    if attachment(&start).is_some() {
        let editable = writes(account, &space(&start));
        return rsx! { OpenedFile { id, editable, onclose } };
    }
    rsx! { TextFile { start, onclose } }
}
/// Saves by itself while one writes. What another device changes meanwhile is brought in.
#[component]
fn TextFile(start: Doc, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut base_of = use_signal(|| start.clone());
    let mut text = use_signal(|| words(&start, "content").to_owned());
    let mut state = use_signal(String::new);
    let scope = space(&start);
    let editable = writes(account, &scope);
    let name = base(words(&start, "path")).to_owned();
    let is_note = matches!(ending(&name).as_str(), "md" | "markdown");
    // The text as it stands in the file
    let mut source = use_signal(|| false);
    let hand = use_hand(use_signal(|| space(&start)));
    let pen = use_pen();
    let mut save = move || -> bool {
        let was = base_of.peek().clone();
        let mut mine = was.clone();
        mine.insert("content".into(), text.peek().clone().into());
        let changed = *text.peek() != words(&was, "content");
        let Some(theirs) = account.client().record("docs", words(&was, "id")) else {
            state.set(t("files.baska_yerde_silindi"));
            return !changed;
        };
        if theirs != was {
            mine = merge_record(&was, &mine, &theirs);
            if words(&mine, "content") != *text.peek() {
                text.set(words(&mine, "content").into());
            }
        }
        if !editable || !changed {
            base_of.set(theirs);
            return true;
        }
        if text.peek().len() > TEXT {
            state.set(t("files.bulut_icin_cok_buyuk"));
            return false;
        }
        if !account.put("docs", mine) {
            state.set(t("files.kaydedilemedi"));
            return false;
        }
        base_of.set(
            account
                .client()
                .record("docs", words(&was, "id"))
                .unwrap_or_default(),
        );
        state.set(t("files.kaydedildi"));
        true
    };
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_millis(1500)).await;
            save();
        }
    });
    // Another file or another page took its place.
    use_drop(move || {
        save();
    });
    let mut asked = use_signal(|| false);
    let mut leave = move |()| if save() { onclose(()) } else { asked.set(true) };
    rsx! {
        Sheet { title: name.clone(), class: "note-sheet", onclose: leave,
            if is_note {
                div { class: "row note-bar", div { class: "seg",
                    button { r#type: "button", class: if !source() { "on" }, aria_pressed: !source(), onclick: move |_| source.set(false), {t("files.belge_gorunumu")} }
                    button { r#type: "button", class: if source() { "on" }, aria_pressed: source(), onclick: move |_| source.set(true), {either("Kaynak metin", "Source")} }
                } }
            }
            if is_note && !source() {
                div { class: "rich",
                    if editable { Bar { hand } }
                    RichText { text, label: name.clone(), hand, readonly: !editable, oninput: move |()| state.set(String::new()) }
                }
            }
            else {
                div { class: "rich code-box",
                    CodeBar { pen, readonly: !editable }
                    Code { name: name.clone(), text, pen, readonly: !editable, oninput: move |()| state.set(String::new()) }
                }
            }
            if let Some(space) = scope.clone() { Comments { on: "docs", id: words(&start, "id").to_owned(), space } }
            div { class: "row foot",
                span { class: "muted", role: "status", "{state}" } span { class: "spacer" }
                button { class: "btn", onclick: move |_| { let mut d = base_of(); d.insert("content".into(), text().into()); save_outside(account, d) }, Icon { d: icon::DOWNLOAD } {t("files.indir")} }
                button { class: "btn primary", onclick: move |_| leave(()), {t("create.kapat")} }
            }
            if asked() { Ask { text: with("files.kaydedilmemis_degisiklikler_kaybolsun_mu", &name), yes: t("create.kapat"), onanswer: move |yes| { asked.set(false); if yes { onclose(()) } } } }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn doc(path: &str) -> Doc {
        json!({"path": path}).as_object().unwrap().clone()
    }
    #[test]
    fn paths() {
        assert_eq!(
            [tidy(" a\\b /../c.txt"), tidy("/x//"), tidy("/")],
            ["a/b/c.txt", "x/", ""]
        );
        assert_eq!(
            [base("a/b/"), base("c.txt"), parent("a/b/"), parent("c")],
            ["b", "c.txt", "a", ""]
        );
        assert!(within("a/b", "a") && within("a/", "a") && !within("ab", "a") && within("x", ""));
        assert_eq!(
            [
                rebase("a/b/c", "a/b", "z"),
                rebase("a/b/", "a/b", "q/z"),
                rebase("ab", "a", "z")
            ],
            ["z/c", "q/z/", "ab"]
        );
        assert!(is_name("a b.txt") && !is_name(" . ") && !is_name("a/b"));
    }
    #[test]
    fn names() {
        let taken = |n: &[&str]| n.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(free("a.txt", &taken(&["b"])), "a.txt");
        assert_eq!(
            free("a (2).txt", &taken(&["a (2).txt", "a (3).txt"])),
            "a (4).txt"
        );
        assert_eq!(free(".env", &taken(&[".env"])), ".env (2)");
        let docs = ["a/b/c.txt", "a/d/", "e.md"].map(doc);
        assert_eq!(
            names_in(&docs, "a").into_iter().collect::<Vec<_>>(),
            ["b", "d"]
        );
        assert_eq!(
            names_in(&docs, "").into_iter().collect::<Vec<_>>(),
            ["a", "e.md"]
        );
        assert_eq!(
            folders(&docs).into_iter().collect::<Vec<_>>(),
            ["", "a", "a/b", "a/d"]
        );
    }
    #[test]
    fn text_or_not() {
        assert_eq!(as_text("\u{feff}çay".as_bytes()).as_deref(), Some("çay"));
        assert!(as_text(b"a\0b").is_none() && as_text(&[0xff, 0xfe]).is_none());
    }
}
