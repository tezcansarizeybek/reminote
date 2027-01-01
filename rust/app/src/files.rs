//! Files: text that is edited here, and anything else as an attachment. A record holds its whole path; a folder is
//! there because files are in it, or because of a marker whose path ends in "/" (web/src/files.ts, doc-paths.ts).
use crate::{
    history::History,
    home::Screen,
    house::stock::{Search, finds, sort_key, space},
    language::{self, t, with, with_two},
    markdown::Markdown,
    pictures::{self, ending, mime, upload_failed},
    plan::{dates::parse, items::words},
    platform,
    session::Account,
    ui::{Ask, Empty, Field, FormFoot, Icon, Sheet, icon},
};
use dioxus::{core::spawn_forever, prelude::*};
use reminote_client::{Doc, Error, Place, files::File, merge::merge_record, sync::Role};
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};

/// As much text as a record may hold.
const TEXT: usize = 900 * 1024;

// Paths

fn tidy(path: &str) -> String {
    let parts: Vec<&str> = path
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|p| !matches!(*p, "" | "." | ".."))
        .collect();
    let folder = path.trim_end().ends_with(['/', '\\']) && !parts.is_empty();
    parts.join("/") + if folder { "/" } else { "" }
}
fn base(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
}
fn parent(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit_once('/')
        .map_or("", |p| p.0)
}
fn join(folder: &str, name: &str) -> String {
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
fn free(name: &str, taken: &BTreeSet<String>) -> String {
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
fn names_in(docs: &[Doc], folder: &str) -> BTreeSet<String> {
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
fn attachment(d: &Doc) -> Option<String> {
    d.get("attachment")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

// What can be done

fn inside(account: Account, scope: &Option<String>) -> Vec<Doc> {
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
async fn bytes_of(account: Account, d: &Doc) -> Option<File> {
    account
        .client()
        .download(&attachment(d)?, &space(d).into())
        .await
        .ok()
        .flatten()
}
fn save_outside(account: Account, d: Doc) {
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
}
#[component]
pub fn Files() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let client = account.records();
    let mut scope = use_signal(|| account.place("docs"));
    let mut folder = use_signal(String::new);
    let query = use_signal(String::new);
    let mut over = use_signal(|| None::<Over>);
    let mut busy = use_signal(|| false);
    let spaces: Vec<_> = client
        .spaces()
        .into_iter()
        .filter(|s| s.shares("docs"))
        .collect();
    let here = scope().filter(|s| spaces.iter().any(|x| x.id == *s));
    let editable = here.as_ref().is_none_or(|s| {
        spaces
            .iter()
            .any(|x| x.id == *s && x.role != Some(Role::View) && x.takes("docs"))
    });
    let docs = inside(account, &here);
    let all = folders(&docs);
    let at = if all.contains(&folder()) {
        folder()
    } else {
        String::new()
    };
    let searching = !query().trim().is_empty();
    let mut dirs: Vec<String> = all
        .iter()
        .filter(|f| !f.is_empty() && !searching && parent(f) == at)
        .cloned()
        .collect();
    dirs.sort_by_cached_key(|f| sort_key(base(f)));
    let mut files: Vec<Doc> = docs
        .iter()
        .filter(|d| !words(d, "path").ends_with('/'))
        .filter(|d| {
            if searching {
                finds(&query(), words(d, "path"))
            } else {
                parent(&tidy(words(d, "path"))) == at
            }
        })
        .cloned()
        .collect();
    files.sort_by_cached_key(|d| sort_key(base(words(d, "path"))));
    let crumbs: Vec<(String, String)> = std::iter::successors(Some(at.clone()), |p| {
        (!p.is_empty()).then(|| parent(p).to_owned())
    })
    .map(|p| {
        (
            p.clone(),
            if p.is_empty() {
                t("nav.dosyalar")
            } else {
                base(&p).to_owned()
            },
        )
    })
    .collect::<Vec<_>>()
    .into_iter()
    .rev()
    .collect();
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
    rsx! {
        if !spaces.is_empty() {
            div { class: "chips",
                button { class: if here.is_none() { "chip on" } else { "chip" }, onclick: move |_| { scope.set(None); folder.set(String::new()) }, Icon { d: icon::LOCK } " " {t("places.kisisel")} }
                for s in spaces.clone() { button { key: "{s.id}", class: if here.as_ref() == Some(&s.id) { "chip on" } else { "chip" }, onclick: move |_| { scope.set(Some(s.id.clone())); folder.set(String::new()) }, Icon { d: icon::USERS } " {s.name}" } }
            }
        }
        div { class: "page-head",
            if !docs.is_empty() { Search { value: query, hint: t("main.ara") } }
            if editable {
                button { class: "btn", onclick: move |_| over.set(Some(Over::NewFolder)), Icon { d: icon::FOLDER_PLUS } {t("files.yeni_klasor")} }
                button { class: "btn", disabled: busy(), onclick: upload, Icon { d: icon::UPLOAD } {if busy() { t("files.yukleniyor") } else { t("files.dosya_yukle") }} }
                button { class: "btn primary", onclick: move |_| over.set(Some(Over::NewFile)), Icon { d: icon::FILE_PLUS } {t("files.yeni_dosya")} }
            }
        }
        if !at.is_empty() && !searching { nav { class: "crumbs", for (i, (path, name)) in crumbs.into_iter().enumerate() { span { key: "{path}", if i > 0 { "/ " } button { class: "link", onclick: move |_| folder.set(path.clone()), "{name}" } } } } }
        if dirs.is_empty() && files.is_empty() { Empty { d: icon::FOLDER, text: t(if searching { "notes.eslesen_not_yok" } else { "files.bulut_bos" }) } }
        else {
            div { class: "list file-list",
                for f in dirs {
                    div { key: "{f}", class: "item",
                        button { class: "link grow file-row", onclick: { let f = f.clone(); move |_| folder.set(f.clone()) }, Icon { d: icon::FOLDER } span { class: "name", {base(&f)} } small { class: "muted", {with("notes.kayit", count(&f))} } }
                        button { class: "icon-btn", aria_label: format!("{}: {}", t("budgets.duzenle"), base(&f)), onclick: { let thing = thing(f.clone(), None); move |_| over.set(Some(Over::Menu(thing.clone()))) }, Icon { d: icon::MORE } }
                    }
                }
                for d in files {
                    {
                        let (id, path) = (words(&d, "id").to_owned(), tidy(words(&d, "path")));
                        let name = if searching { path.clone() } else { base(&path).to_owned() };
                        let (d_icon, menu) = (if attachment(&d).is_some() { icon::CLIP } else { icon::FILE }, thing(path, Some(id.clone())));
                        let day = parse(words(&d, "updated_at")).map(|at| language::short_day(at.date_naive())).unwrap_or_default();
                        rsx! { div { key: "{id}", class: "item",
                            button { class: "link grow file-row", onclick: { let id = id.clone(); move |_| screen.file.set(Some(id.clone())) }, Icon { d: d_icon } span { class: "name", "{name}" } small { class: "muted", "{day}" } }
                            button { class: "icon-btn", aria_label: format!("{}: {name}", t("budgets.duzenle")), onclick: move |_| over.set(Some(Over::Menu(menu.clone()))), Icon { d: icon::MORE } }
                        } }
                    }
                }
            }
        }
        if let Some(id) = opened { OpenFile { key: "{id}", id, onclose: move |_| screen.file.set(None) } }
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
    let name = use_signal(|| start.clone());
    let now = name().trim().to_owned();
    let there = now != start && taken.contains(&now);
    let save = move |()| {
        if *name.peek().trim() != start {
            onname(name.peek().trim().to_owned());
        }
        onclose(());
    };
    rsx! {
        Sheet { title, onclose,
            Field { label: t("files.dosya_adi"), value: name, bad: there }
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
/// Every folder of every place, as a list to choose from.
#[component]
fn MoveTo(thing: Thing, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let client = account.client();
    let places = std::iter::once((None, t("places.kisisel"))).chain(
        client
            .spaces()
            .into_iter()
            .filter(|s| s.takes("docs") && s.role != Some(Role::View))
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
    let name = base(words(&start, "path")).to_owned();
    if let Some(file) = attachment(&start) {
        let picture = mime(&name).starts_with("image/") || mime(&name).starts_with("audio/");
        return rsx! {
            Sheet { title: name.clone(), class: "wide-sheet", onclose,
                if picture { div { class: "md", pictures::Picture { id: file, name: name.clone() } } }
                else { p { class: "hint", {t("files.ikili_dosya")} } }
                div { class: "row foot", span { class: "spacer" } button { class: "btn primary", onclick: move |_| save_outside(account, start.clone()), Icon { d: icon::DOWNLOAD } {t("files.indir")} } }
            }
        };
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
    let editable = space(&start).is_none_or(|s| {
        account
            .client()
            .spaces()
            .iter()
            .any(|x| x.id == s && x.role != Some(Role::View))
    });
    let name = base(words(&start, "path")).to_owned();
    let is_note = matches!(ending(&name).as_str(), "md" | "markdown");
    let mut reading = use_signal(|| is_note && !words(&start, "content").is_empty());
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
    let mut asked = use_signal(|| false);
    let mut leave = move |()| if save() { onclose(()) } else { asked.set(true) };
    rsx! {
        Sheet { title: name.clone(), class: "note-sheet", onclose: leave,
            if is_note {
                div { class: "row note-bar", div { class: "seg",
                    button { r#type: "button", class: if reading() { "on" }, aria_pressed: reading(), onclick: move |_| reading.set(true), {t("files.onizleme")} }
                    button { r#type: "button", class: if !reading() { "on" }, aria_pressed: !reading(), onclick: move |_| reading.set(false), {t("budgets.duzenle")} }
                } }
            }
            if reading() { Markdown { text: text(), pictures: true } }
            else { textarea { class: "note-text code", rows: "20", spellcheck: "false", readonly: !editable, value: "{text}", aria_label: "{name}", oninput: move |e| { text.set(e.value()); state.set(String::new()) } } }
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
