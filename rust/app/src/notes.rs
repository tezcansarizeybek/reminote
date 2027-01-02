//! Notes: the list, and the editor, which saves by itself while one writes. What another device changes in the same
//! note meanwhile is brought into it (web/src/notes.ts).
use crate::{
    comments::{Comments, Count},
    history::History,
    home::{Screen, use_add},
    house::stock::{finds, space},
    language::{self, either, t, with},
    markdown::{Markdown, plain},
    menu::{Bulk, More, Picked, Scopes, pick, shows, use_menu, use_scope},
    pictures,
    plan::{
        board::toggle_item,
        editor::{MORNING, Open, Remind, When, due_change, reminds},
        items::{due, folder, is_special, is_todo, on, words},
        tasks::{FolderHead, order},
    },
    platform,
    rich::{Act, Bar, RichText, use_hand},
    senses::{Record, document},
    session::Account,
    templates::{SaveTemplate, Templates},
    ui::{Ask, Empty, Field, Icon, Line, Sheet, Swatches, Who, color_class, icon, read_time},
};
use dioxus::{
    html::{Key, NamedKey},
    prelude::*,
};
use reminote_client::{Doc, merge::merge_record};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

/// Its title, or the beginning of its text.
pub fn title_of(n: &Doc) -> String {
    let title = words(n, "title").trim();
    if !title.is_empty() {
        return title.into();
    }
    let content = words(n, "content");
    let start = content
        .char_indices()
        .nth(600)
        .map_or(content, |(i, _)| &content[..i]);
    let text = plain(start);
    let first: Vec<&str> = text
        .lines()
        .map(|l| l.trim_start_matches(['☐', '☑']).trim())
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    if first.is_empty() {
        return t("notes.basliksiz");
    }
    let more = if first.len() > 6 { "…" } else { "" };
    first[..first.len().min(6)]
        .join(" ")
        .trim_end_matches(|c| " .,;:!?…-".contains(c))
        .to_owned()
        + more
}
pub fn tags(n: &Doc) -> Vec<String> {
    n.get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| Some(t.as_str()?.to_owned()))
        .collect()
}
#[component]
pub fn Notes() -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let query = use_context::<Screen>().query;
    let mut templates = use_signal(|| false);
    let mut tag = use_signal(|| None::<String>);
    let mut inside = use_signal(|| None::<String>);
    let mut picked: Picked = use_signal(|| None);
    use_add(move || {
        let folder = inside.peek().clone().unwrap_or_default();
        screen.editor.set(Some(Open::note_in(folder)));
    });
    let (client, scope) = (account.records(), use_scope()());
    let everywhere: Vec<Doc> = client
        .records("notes")
        .into_iter()
        .filter(|n| !is_todo(n) && !is_special(n))
        .collect();
    let all: Vec<Doc> = everywhere
        .iter()
        .filter(|n| shows(&scope, space(n).as_deref()))
        .cloned()
        .collect();
    let here = inside().filter(|f| all.iter().any(|n| folder(n).as_ref() == Some(f)));
    let chosen = tag().filter(|t| all.iter().any(|n| tags(n).contains(t)));
    let searching = !query().trim().is_empty() || chosen.is_some();
    let found = |n: &Doc| {
        chosen.as_ref().is_none_or(|t| tags(n).contains(t))
            && finds(
                &query(),
                &format!(
                    "{} {} {}",
                    words(n, "title"),
                    words(n, "content"),
                    tags(n).join(" ")
                ),
            )
    };
    let mut folders: BTreeMap<String, usize> = BTreeMap::new();
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for n in &all {
        if let Some(f) = folder(n) {
            *folders.entry(f).or_default() += 1;
        }
        for t in tags(n) {
            *used.entry(t).or_default() += 1;
        }
    }
    // A search looks into every folder.
    let mut list: Vec<Doc> = all
        .iter()
        .filter(|n| found(n) && (searching && here.is_none() || folder(n) == here))
        .cloned()
        .collect();
    list.sort_by(order);
    let shown = list.clone();
    let (pinned, rest): (Vec<Doc>, Vec<Doc>) = list.into_iter().partition(|n| on(n, "is_pinned"));
    let (both, none) = (
        !pinned.is_empty() && !rest.is_empty(),
        pinned.is_empty() && rest.is_empty(),
    );
    rsx! {
        div { class: "page-head",
            Scopes { scope, records: everywhere }
        }
        div { class: "toolbar list-tools",
            span { class: "status", {with("notes.kayit", all.len())} }
            span { class: "spacer" }
            button { class: "btn small", onclick: move |_| templates.set(true), Icon { d: icon::LAYOUT } {t("templates.sablondan")} }
            button { class: if picked().is_some() { "btn small on" } else { "btn small" }, "data-select-mode": "true", aria_pressed: picked().is_some(), onclick: move |_| { let on = picked.peek().is_some(); picked.set((!on).then(BTreeSet::new)) }, Icon { d: icon::LIST_CHECKS } {t("bulk.sec")} }
        }
        if templates() { Templates { onclose: move |_| templates.set(false), onopen: move |open| { templates.set(false); screen.editor.set(Some(open)) } } }
        if used.len() > 1 || chosen.is_some() {
            div { class: "chips note-tags",
                for (name, n) in used { button { key: "{name}", class: if chosen.as_ref() == Some(&name) { "chip on" } else { "chip" }, onclick: { let (name, off) = (name.clone(), chosen.as_ref() == Some(&name)); move |_| tag.set((!off).then(|| name.clone())) }, "#{name} " span { class: "count", "{n}" } } }
            }
        }
        if let Some(name) = here.clone() {
            FolderHead { name: name.clone(), back: t("recipes.notlar"), notes: all.iter().filter(|n| folder(n).as_ref() == Some(&name)).cloned().collect::<Vec<_>>(), onmove: move |to| inside.set(to) }
        } else if !folders.is_empty() && !searching {
            div { class: "folder-row",
                for (name, n) in folders {
                    button { key: "{name}", class: "folder-tile", onclick: { let name = name.clone(); move |_| inside.set(Some(name.clone())) },
                        span { class: "folder-ico", Icon { d: icon::FOLDER } } span { class: "folder-text", b { "{name}" } small { {with("notes.kayit", n)} } }
                    }
                }
            }
        }
        if !client.is_ready() { p { class: "hint", {t("main.sifreli_kayitlariniz_hazirlaniyor")} } }
        else if all.is_empty() { Empty { d: icon::NOTE, text: t("notes.henuz_not_yok_ekle_ile_ekleyin") } }
        else if none && (searching || here.is_some()) { Empty { d: icon::NOTE, text: t("notes.eslesen_not_yok") } }
        for (label, list) in [("notes.sabitlenenler", pinned), ("notes.digerleri", rest)] {
            if !list.is_empty() {
                if both { h3 { class: "section-title", {t(label)} } }
                div { class: if picked().is_some() { "note-grid selecting" } else { "note-grid" }, for n in list { Card { key: "{words(&n, \"id\")}", note: n, picked } } }
            }
        }
        Bulk { picked, shown }
    }
}
#[component]
fn Card(note: Doc, picked: Picked) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let n = note;
    let (id, pinned, content) = (
        words(&n, "id").to_owned(),
        on(&n, "is_pinned"),
        words(&n, "content"),
    );
    // A card shows the beginning only.
    let short = content
        .char_indices()
        .nth(700)
        .map_or(content, |(i, _)| {
            content[..i]
                .rsplit_once('\n')
                .map_or(&content[..i], |c| c.0)
        })
        .to_owned();
    let color = color_class(words(&n, "color"));
    let (title, tags, at, shared) = (title_of(&n), tags(&n), due(&n), space(&n));
    let check = {
        let id = id.clone();
        move |which: usize| {
            if let Some(mut n) = account.client().record("notes", &id) {
                let content = toggle_item(words(&n, "content"), which);
                n.insert("content".into(), content.into());
                account.put("notes", n);
            }
        }
    };
    let pin = {
        let id = id.clone();
        move |e: MouseEvent| {
            e.stop_propagation();
            if let Some(mut n) = account.client().record("notes", &id) {
                n.insert("is_pinned".into(), (!pinned).into());
                account.put("notes", n);
            }
        }
    };
    let chosen = picked().is_some_and(|ids| ids.contains(&id));
    let open = {
        let id = id.clone();
        use_callback(move |()| {
            if picked.peek().is_some() {
                pick(picked, &id);
            } else {
                screen.editor.set(Some(Open::Note(id.clone())));
            }
        })
    };
    let menu = use_menu("notes", id.clone(), open, Some(picked));
    let changed = changed_on(&n);
    rsx! {
        article { class: format!("card note {}{}{color}", if pinned { "pinned " } else { "" }, if chosen { "selected " } else { "" }), tabindex: "0", oncontextmenu: menu, onclick: move |_| open(()),
            onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { open(()) },
            h3 { span { class: "title", "{title}" }
                button { class: "pin-toggle", aria_pressed: pinned, aria_label: t(if pinned { "notes.sabitlemeyi_kaldir" } else { "notes.sabitle" }), onclick: pin, Icon { d: icon::PIN } }
                More { coll: "notes", id: id.clone(), onedit: open, picked }
            }
            if !short.trim().is_empty() { Markdown { text: short, oncheck: check } }
            div { class: "meta",
                if let Some(at) = at { span { class: "due", Icon { d: icon::BELL } {language::short_day(at.date_naive())} " " {language::time(at.time())} } }
                for tag in tags { span { key: "{tag}", class: "tag", "#{tag}" } }
                crate::ui::Shared { space: shared }
                Count { id }
                span { class: "grow" }
                if let Some(day) = changed { span { "{day}" } }
            }
        }
    }
}
/// The day it was last written in.
fn changed_on(n: &Doc) -> Option<String> {
    let at = crate::plan::dates::parse(words(n, "updated_at"))?;
    Some(language::short_day(at.date_naive()))
}
fn color_of(n: &Doc) -> String {
    Some(words(n, "color"))
        .filter(|c| !c.is_empty())
        .unwrap_or("default")
        .into()
}
/// The note as it is typed now, on top of `base`.
#[derive(Clone, Copy, PartialEq)]
struct Draft {
    base: Signal<Doc>,
    title: Signal<String>,
    content: Signal<String>,
    pinned: Signal<bool>,
    color: Signal<String>,
    folder: Signal<String>,
    tags: Signal<String>,
    day: Signal<Option<chrono::NaiveDate>>,
    time: Signal<String>,
    remind: Signal<Option<i64>>,
    who: Signal<Option<String>>,
}
fn split_tags(text: &str) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for tag in text
        .split(',')
        .map(|t| t.trim().trim_start_matches('#').to_owned())
        .filter(|t| !t.is_empty())
    {
        if !all.contains(&tag) {
            all.push(tag);
        }
    }
    all
}
impl Draft {
    /// Only what was changed here: the rest of a note stays as it is.
    fn note(self) -> Doc {
        let base = self.base.peek().clone();
        let mut n = base.clone();
        let mut set = |key: &str, now: Value, before: Value| {
            if now != before {
                n.insert(key.into(), now);
            }
        };
        set(
            "title",
            self.title.peek().trim().into(),
            words(&base, "title").into(),
        );
        set(
            "content",
            self.content.peek().clone().into(),
            words(&base, "content").into(),
        );
        set(
            "is_pinned",
            (*self.pinned.peek()).into(),
            on(&base, "is_pinned").into(),
        );
        set(
            "color",
            self.color.peek().clone().into(),
            color_of(&base).into(),
        );
        set(
            "folder",
            self.folder.peek().trim().into(),
            folder(&base).unwrap_or_default().into(),
        );
        set(
            "tags",
            json!(split_tags(&self.tags.peek())),
            json!(tags(&base)),
        );
        set("remind", json!(*self.remind.peek()), json!(reminds(&base)));
        if let Some(time) = read_time(&self.time.peek())
            && let Some(at) = due_change(due(&base), *self.day.peek(), time)
        {
            n.insert("due_at".into(), at);
        }
        n
    }
    /// Puts a note into the fields. Those that say the same already are left alone: the caret would jump.
    fn show(mut self, n: &Doc) {
        fn put<T: PartialEq + 'static>(mut field: Signal<T>, now: T) {
            if *field.peek() != now {
                field.set(now);
            }
        }
        if words(n, "title") != self.title.peek().trim() {
            self.title.set(words(n, "title").into());
        }
        put(self.content, words(n, "content").into());
        put(self.pinned, on(n, "is_pinned"));
        put(self.color, color_of(n));
        if folder(n).unwrap_or_default() != self.folder.peek().trim() {
            self.folder.set(folder(n).unwrap_or_default());
        }
        if tags(n) != split_tags(&self.tags.peek()) {
            self.tags.set(tags(n).join(", "));
        }
        put(self.remind, reminds(n));
        let at = due(n);
        put(self.day, at.map(|d| d.date_naive()));
        if let Some(at) = at {
            put(self.time, at.format("%H:%M").to_string());
        }
    }
    /// Saves what changed; false when it could not be kept.
    fn save(mut self, account: Account) -> bool {
        let (mut mine, base) = (self.note(), self.base.peek().clone());
        let (id, moved) = (
            words(&base, "id").to_owned(),
            space(&base) != *self.who.peek(),
        );
        let newest = (!id.is_empty())
            .then(|| account.client().record("notes", &id))
            .flatten();
        let changed = mine != base || (moved && !id.is_empty());
        if let Some(theirs) = newest.filter(|n| *n != base) {
            mine = merge_record(&base, &mine, &theirs);
            if words(&theirs, "content") != words(&base, "content") {
                account.say(t("notes.baskasinin_degisikligi_eklendi"));
            }
            self.show(&mine);
            if space(&theirs) != space(&base) && !moved {
                self.who.set(space(&theirs));
            }
            if !changed {
                self.base.set(theirs);
                return true;
            }
        }
        // A note with nothing in it is not one yet.
        if !changed
            || (id.is_empty()
                && self.title.peek().trim().is_empty()
                && self.content.peek().trim().is_empty())
        {
            return true;
        }
        let Some(id) = account.save_as(
            "notes",
            mine,
            &reminote_client::Place::from(self.who.peek().clone()),
        ) else {
            return false;
        };
        self.base
            .set(account.client().record("notes", &id).unwrap_or_default());
        true
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Over {
    History,
    Template,
}
#[component]
pub fn NoteEditor(open: Open, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let start = use_hook(|| {
        let found = if let Open::Note(id) = &open {
            account.client().record("notes", id)
        } else {
            None
        };
        found.unwrap_or_else(|| {
            let fields = json!({"kind": "note", "title": "", "content": "", "is_done": false, "is_pinned": false, "due_at": null, "tags": [], "has_audio": false});
            fields.as_object().cloned().unwrap_or_default()
        })
    });
    let (given_title, given_text, given_folder, given_tags) = match &open {
        Open::NewNote {
            title,
            content,
            folder,
            tags,
        } => (title.clone(), content.clone(), folder.clone(), tags.clone()),
        _ => (
            words(&start, "title").into(),
            words(&start, "content").into(),
            folder(&start).unwrap_or_default(),
            tags(&start),
        ),
    };
    let at = due(&start);
    let is_new = !matches!(open, Open::Note(_));
    let draft = Draft {
        base: use_signal(|| start.clone()),
        title: use_signal(|| given_title),
        content: use_signal(|| given_text),
        pinned: use_signal(|| on(&start, "is_pinned")),
        color: use_signal(|| color_of(&start)),
        folder: use_signal(|| given_folder),
        tags: use_signal(|| given_tags.join(", ")),
        day: use_signal(|| at.map(|d| d.date_naive())),
        time: use_signal(|| at.map_or(MORNING, |d| d.time()).format("%H:%M").to_string()),
        remind: use_signal(|| reminds(&start)),
        who: use_signal(|| {
            if is_new {
                account.place("notes")
            } else {
                space(&start)
            }
        }),
    };
    let hand = use_hand(draft.who);
    let mut asked = use_signal(|| false);
    let mut over = use_signal(|| None::<Over>);
    let mut attaching = use_signal(|| false);
    let mut failed = use_signal(|| false);
    let mut saved = use_signal(|| false);
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_millis(1500)).await;
            let before = draft.base.peek().clone();
            let kept = draft.save(account);
            failed.set(!kept);
            if kept && *draft.base.peek() != before {
                saved.set(true);
            }
        }
    });
    let mut leave = move |()| {
        if draft.save(account) {
            onclose(());
        } else {
            failed.set(true);
        }
    };
    let mut content = draft.content;
    let (mut title, mut pinned) = (draft.title, draft.pinned);
    let attach = move |_| async move {
        attaching.set(true);
        let lines = pictures::attach(account, draft.who.peek().clone().into()).await;
        if !lines.is_empty() {
            hand.act(Act::Insert(lines.join("\n\n")));
        }
        attaching.set(false);
    };
    let reading = use_signal(String::new);
    let read_photo = move |_| async move {
        let endings: Vec<&str> = pictures::PICTURES.into_iter().chain(["pdf"]).collect();
        if let Some((name, bytes)) = platform::pick(&endings, false).await.pop() {
            match document(&name, bytes, reading).await {
                Ok(text) => hand.act(Act::Insert(text)),
                Err(e) => account.say(e),
            }
        }
    };
    let id = words(&draft.base.read(), "id").to_owned();
    let gone = id.clone();
    let color = color_class(&(draft.color)());
    rsx! {
        Sheet { title: t("notes.not"), class: "note-sheet {color}", onclose: leave,
            div { class: "note-head",
                div { class: "title-line", Line { value: title(), hint: t("planning.baslik"), oninput: move |v| title.set(v) } }
                if !id.is_empty() { button { class: "icon-btn", r#type: "button", title: t("notes.duzenleme_gecmisi"), aria_label: t("notes.duzenleme_gecmisi"), onclick: move |_| over.set(Some(Over::History)), Icon { d: icon::HISTORY } } }
                button { class: "icon-btn", r#type: "button", title: t("templates.sablon_olarak_kaydet"), aria_label: t("templates.sablon_olarak_kaydet"), onclick: move |_| over.set(Some(Over::Template)), Icon { d: icon::LAYOUT } }
                button { class: if pinned() { "icon-btn pin-toggle on" } else { "icon-btn pin-toggle" }, r#type: "button", aria_pressed: pinned(), title: t("notes.sabitle"), aria_label: t("notes.sabitle"), onclick: move |_| pinned.toggle(), Icon { d: icon::PIN } }
            }
            div { class: "rich",
                Bar { hand }
                div { class: "rich-media",
                    button { class: "tb tb-media", r#type: "button", disabled: attaching(), onclick: attach, Icon { d: icon::IMAGE } span { {t("media.addPhoto")} } }
                    button { class: "tb tb-media", r#type: "button", disabled: !reading().is_empty(), onclick: read_photo, Icon { d: icon::SCAN_TEXT } span { {either("Fotoğraftaki yazı", "Text of a photo")} } }
                    Record { ontext: move |(_, said): (usize, String)| hand.act(Act::Insert(said)) }
                    if !reading().is_empty() { span { class: "rich-status", role: "status", "{reading}" } }
                }
                RichText { text: content, label: t("notes.metin"), hand, first: is_new }
            }
            div { class: "note-opts",
                Field { label: t("folders.klasor"), value: draft.folder, hint: t("folders.ornek_is") }
                Field { label: t("notes.etiketler"), value: draft.tags, hint: t("notes.is_ev") }
                When { day: draft.day, time: draft.time }
                if (draft.day)().is_some() { Remind { value: draft.remind } }
                Who { coll: "notes", value: draft.who }
                div { class: "opts-wide", Swatches { value: draft.color } }
            }
            if !id.is_empty() { Comments { on: "notes", id: id.clone(), space: space(&draft.base.read()).unwrap_or_default() } }
            if failed() { p { class: "error", role: "alert", {t("main.bir_seyler_ters_gitti_tekrar_deneyin")} } }
            div { class: "row foot",
                if !id.is_empty() {
                    button { class: "btn danger", r#type: "button", onclick: move |_| asked.set(true), {t("notes.sil")} }
                    button { class: "btn", r#type: "button", onclick: move |_| { let text = [title(), plain(&content())].join("\n\n"); if platform::copy(text.trim()) { account.say(t("notes.panoya_kopyalandi")) } }, {t("notes.metni_kopyala")} }
                }
                if saved() && !failed() { span { class: "save-state", role: "status", {t("files.kaydedildi")} } }
                span { class: "spacer" }
                button { class: "btn primary", r#type: "button", onclick: move |_| leave(()), {t("create.kapat")} }
            }
            match over() {
                Some(Over::Template) => rsx! { SaveTemplate { note: draft.note(), onclose: move |_| over.set(None) } },
                Some(Over::History) => rsx! { History { coll: "notes", id: id.clone(), space: space(&draft.base.read()), onclose: move |_| over.set(None), onrestore: move |was: Doc| {
                    title.set(words(&was, "title").into());
                    content.set(words(&was, "content").into());
                } } },
                None => rsx! {},
            }
            if asked() {
                Ask { text: t("notes.bu_not_silinsin_mi"), yes: t("notes.sil"), onanswer: move |yes| { asked.set(false); if yes { account.remove("notes", &gone); onclose(()) } } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_tags() {
        VirtualDom::new(|| rsx! {}).in_scope(dioxus::core::ScopeId::ROOT, || {
            let n = |title: &str, content: &str| {
                title_of(
                    json!({"title": title, "content": content})
                        .as_object()
                        .unwrap(),
                )
            };
            assert_eq!(n(" Ad ", "x"), "Ad");
            assert_eq!(
                n("", "&nbsp;\n\n## bir iki üç dört beş altı yedi\nson"),
                "bir iki üç dört beş altı…"
            );
            assert_eq!(n("", "- [ ] süt al."), "süt al");
            assert_eq!(n("", " "), t("notes.basliksiz"));
        });
        assert_eq!(split_tags("iş, #ev,, iş "), ["iş", "ev"]);
    }
}
