//! A file that is no text: a picture, a PDF or an Office file is shown, the words of a document or of slides can be
//! changed, and on a computer any of them opens in its own program. What is saved there comes back as a new version.
use crate::{
    comments::Comments,
    files::{attachment, base, bytes_of, free, inside, join, names_in, parent, save_outside, tidy},
    language::{either, t, with},
    office::{self, Line},
    pictures::{Picture, ending, mime, upload_failed},
    plan::items::words,
    platform::{self, HAS_WINDOWS},
    session::Account,
    ui::{Ask, Icon, Sheet, icon},
    workbook::{Workbook, letters},
};
use dioxus::{core::spawn_forever, prelude::*};
use reminote_client::{Doc, new_id, now};
use std::{collections::BTreeMap, rc::Rc, sync::Arc, time::Duration};

/// What the computer may open from here: documents, and no programs or scripts somebody else shared.
const PROGRAMS: [&str; 8] = ["pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf"];
/// As many lines or rows are drawn at once.
const PAGE: usize = 200;

#[derive(Clone, PartialEq)]
enum Shown {
    Loading,
    Lost,
    Picture,
    Pdf,
    Words(Rc<Vec<Line>>),
    /// In `File::book`
    Tables,
    /// Only to be downloaded or opened elsewhere
    Other,
}
fn shown(name: &str, bytes: &[u8]) -> Shown {
    match ending(name).as_str() {
        "pdf" => Shown::Pdf,
        "docx" | "pptx" => office::read(bytes).map_or(Shown::Other, |l| Shown::Words(Rc::new(l))),
        _ => Shown::Other,
    }
}
/// The file as it is open here.
#[derive(Clone, Copy)]
struct File {
    account: Account,
    id: Signal<String>,
    bytes: Signal<Arc<Vec<u8>>>,
    shown: Signal<Shown>,
    /// What an Excel file holds, with what was changed here.
    book: Signal<Option<Workbook>>,
    /// The attachment these bytes are of.
    from: Signal<String>,
    /// Under this name the server knows that this window edits it.
    holder: Signal<Option<String>>,
    status: Signal<String>,
}
impl File {
    fn show(mut self, name: &str, bytes: &[u8]) {
        let book = (ending(name) == "xlsx")
            .then(|| Workbook::open(bytes))
            .flatten();
        self.shown.set(if book.is_some() {
            Shown::Tables
        } else {
            shown(name, bytes)
        });
        self.book.set(book);
    }
    fn record(self) -> Option<Doc> {
        self.account.client().record("docs", &self.id.peek())
    }
    async fn load(mut self) {
        let Some(d) = self.record() else { return };
        let name = base(words(&d, "path")).to_owned();
        if mime(&name).starts_with("image/") || mime(&name).starts_with("audio/") {
            return self.shown.set(Shown::Picture);
        }
        match bytes_of(self.account, &d).await {
            Some(file) => {
                self.show(&name, &file.bytes);
                self.from.set(attachment(&d).unwrap_or_default());
                self.bytes.set(Arc::new(file.bytes));
            }
            None => self.shown.set(Shown::Lost),
        }
    }
    async fn ask(self, holder: &str, release: bool) -> Option<(bool, Option<String>)> {
        let d = self.record()?;
        let space = Some(words(&d, "_space")).filter(|s| !s.is_empty());
        self.account
            .client()
            .hold_file(space, words(&d, "id"), holder, release)
            .await
            .ok()
    }
    /// Whether it can be edited here; says who else does when not.
    async fn take(mut self) -> bool {
        if self.holder.peek().is_some() {
            return true;
        }
        let Ok(holder) = new_id() else { return false };
        // Without a connection saving fails anyway, and one that crosses another becomes a file of its own.
        if let Some((false, by)) = self.ask(&holder, false).await {
            self.status.set(match by {
                Some(by) => with("files.kilitli", by),
                None => t("files.kilitli_diger_pencere"),
            });
            return false;
        }
        self.holder.set(Some(holder));
        true
    }
    /// A new version; or a file beside it when somebody else saved one in the meantime.
    async fn save(mut self, bytes: Vec<u8>) -> bool {
        let Some(mut d) = self.record() else {
            self.status.set(t("files.baska_yerde_silindi"));
            return false;
        };
        let (path, scope) = (
            tidy(words(&d, "path")),
            d.get("_space").and_then(|s| s.as_str()).map(str::to_owned),
        );
        self.status.set(t("files.kaydediliyor"));
        let stored = self
            .account
            .client()
            .upload(base(&path), mime(&path), &bytes, &scope.clone().into())
            .await;
        let id = match stored {
            Ok(id) => id,
            Err(e) => {
                self.status.set(upload_failed(&e));
                return false;
            }
        };
        let crossed = self
            .record()
            .and_then(|d| attachment(&d))
            .unwrap_or_default()
            != *self.from.peek();
        d.insert("attachment".into(), id.clone().into());
        if crossed {
            for key in ["id", "created_at", "updated_at"] {
                d.remove(key);
            }
            let taken = names_in(&inside(self.account, &scope), parent(&path));
            d.insert(
                "path".into(),
                join(parent(&path), &free(base(&path), &taken)).into(),
            );
        }
        let Some(saved) = self.account.save_as("docs", d, &scope.into()) else {
            self.status.set(t("files.kaydedilemedi"));
            return false;
        };
        self.id.set(saved);
        self.from.set(id);
        self.show(&path, &bytes);
        self.bytes.set(Arc::new(bytes));
        self.status.set(if crossed {
            either(
                "Bu dosya başka yerde de değişmiş. Seninki ayrı bir dosya olarak kaydedildi.",
                "This file was changed elsewhere too. Yours was saved as a file of its own.",
            )
        } else {
            format!(
                "{} · {}",
                t("files.kaydedildi"),
                crate::plan::dates::parse(&now())
                    .map(|d| crate::language::time(d.time()))
                    .unwrap_or_default()
            )
        });
        true
    }
}
#[component]
pub fn OpenedFile(id: String, editable: bool, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let file = File {
        account,
        id: use_signal(|| id),
        bytes: use_signal(Default::default),
        shown: use_signal(|| Shown::Loading),
        book: use_signal(|| None),
        from: use_signal(String::new),
        holder: use_signal(|| None),
        status: use_signal(String::new),
    };
    let mut writing = use_signal(|| false);
    let mut changed = use_signal(BTreeMap::<usize, String>::new);
    let mut copy = use_hook(|| CopyValue::new(None::<platform::Copy>));
    let mut elsewhere = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut asked = use_signal(|| false);
    use_future(move || file.load());
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_secs(20)).await;
            let holder = file.holder.peek().clone();
            if let Some(holder) = holder {
                file.ask(&holder, false).await;
            }
        }
    });
    // What the other program saves
    use_future(move || async move {
        loop {
            platform::sleep(Duration::from_secs(2)).await;
            let new = copy.write().as_mut().and_then(platform::Copy::changed);
            if let Some(new) = new {
                busy.set(true);
                file.save(new).await;
                busy.set(false);
            }
        }
    });
    let unsaved = move || {
        !changed.read().is_empty() || file.book.read().as_ref().is_some_and(Workbook::is_changed)
    };
    let mut done = move || {
        // The last of it, when the sheet is closed right after saving there.
        let (mut copy, holder) = (copy.take(), file.holder.peek().clone());
        let (client, record) = (account.client(), file.record());
        let (mut d, from) = match record {
            Some(d) => (d, file.from.peek().clone()),
            None => return,
        };
        spawn_forever(async move {
            if copy.is_some() {
                platform::sleep(Duration::from_millis(1100)).await;
            }
            let space = d.get("_space").and_then(|s| s.as_str()).map(str::to_owned);
            if let Some(bytes) = copy.as_mut().and_then(platform::Copy::changed) {
                let name = base(words(&d, "path")).to_owned();
                match client
                    .upload(&name, mime(&name), &bytes, &space.clone().into())
                    .await
                {
                    Ok(id) if attachment(&d).as_deref() == Some(&from) => {
                        d.insert("attachment".into(), id.into());
                        account.put("docs", d.clone());
                    }
                    Ok(_) => account.say(t("files.uzakta_degisti")),
                    Err(e) => account.say(upload_failed(&e)),
                }
            }
            if let Some(holder) = holder {
                let _ = client
                    .hold_file(space.as_deref(), words(&d, "id"), &holder, true)
                    .await;
            }
        });
    };
    let leave = move |()| {
        // A version being stored is waited for: it would be lost with this window.
        spawn(async move {
            while *busy.peek() {
                platform::sleep(Duration::from_millis(100)).await;
            }
            if !unsaved() {
                done();
                onclose(());
            } else {
                asked.set(true);
            }
        });
    };
    let Some(d) = account.records().record("docs", &(file.id)()) else {
        return rsx! { Sheet { title: "", onclose, p { class: "hint", {t("files.baska_yerde_silindi")} } } };
    };
    let name = base(words(&d, "path")).to_owned();
    let space = words(&d, "_space").to_owned();
    let opens =
        HAS_WINDOWS && PROGRAMS.contains(&ending(&name).as_str()) && !file.bytes.read().is_empty();
    let edit = move |_| async move {
        if file.take().await {
            writing.set(true);
        }
    };
    let outside = {
        let name = name.clone();
        move |_| {
            let (name, mut status) = (name.clone(), file.status);
            async move {
                // Somebody else's turn, or a space only to be read: it can still be looked at.
                let mine = editable && file.take().await;
                match platform::Copy::open(&name, &file.bytes.peek().clone()) {
                    Ok(opened) if mine => {
                        copy.set(Some(opened));
                        elsewhere.set(true);
                        status.set(either("Programda kaydettiğin her sürüm buraya gelir. Bitirince bu pencereyi kapat.", "Every version you save there comes here. Close this when you are done."));
                    }
                    Ok(_) => {}
                    Err(e) => status.set(format!(
                        "{} {e}",
                        either("Açılamadı.", "Could not be opened.")
                    )),
                }
            }
        }
    };
    let save = move |_| async move {
        busy.set(true);
        let new = match file.shown.peek().clone() {
            Shown::Words(lines) => office::write(&file.bytes.peek(), &lines, &changed.peek()),
            _ => file.book.peek().as_ref().and_then(Workbook::save),
        };
        match new {
            Some(new) => {
                if file.save(new).await {
                    changed.write().clear();
                    writing.set(false);
                }
            }
            None => file.status.clone().set(t("files.kaydedilemedi")),
        }
        busy.set(false);
    };
    let give_up = move |_| {
        changed.write().clear();
        writing.set(false);
        if let Some(d) = file.record() {
            file.show(words(&d, "path"), &file.bytes.peek().clone());
        }
    };
    rsx! {
        Sheet { title: name.clone(), class: "wide-sheet file-sheet", onclose: leave,
            match (file.shown)() {
                Shown::Loading => rsx! { p { class: "hint", {t("files.yukleniyor")} } },
                Shown::Lost => rsx! { p { class: "error", role: "alert", {t("attachments.ek_acilamadi_henuz_telefondan_yuklenmemis_olabilir")} } },
                Shown::Other => rsx! { p { class: "hint", {t("files.ikili_dosya")} } },
                Shown::Picture => rsx! { div { class: "md", Picture { id: attachment(&d).unwrap_or_default(), name: name.clone() } } },
                Shown::Pdf => rsx! { Pdf { key: "{file.from}", bytes: (file.bytes)() } },
                Shown::Words(lines) => rsx! { Words { key: "{file.from}", lines, writing: writing(), changed } },
                Shown::Tables => rsx! { Tables { key: "{file.from}", book: file.book, writing: writing() } },
            }
            if !(file.status)().is_empty() { p { class: "hint", role: "status", "{file.status}" } }
            if !space.is_empty() { Comments { on: "docs", id: (file.id)(), space } }
            div { class: "row foot",
                button { class: "btn", onclick: move |_| save_outside(account, d.clone()), Icon { d: icon::DOWNLOAD } {t("files.indir")} }
                if opens { button { class: "btn", disabled: elsewhere() || writing(), onclick: outside, Icon { d: icon::MONITOR } {either("Programında aç", "Open in its program")} } }
                span { class: "spacer" }
                if writing() {
                    button { class: "btn", onclick: give_up, {t("ai.vazgec")} }
                    button { class: "btn primary", disabled: busy() || !unsaved(), onclick: save, {t("ai.kaydet")} }
                } else if editable && matches!((file.shown)(), Shown::Words(_) | Shown::Tables) && !elsewhere() {
                    button { class: "btn primary", onclick: edit, Icon { d: icon::EDIT } {t("budgets.duzenle")} }
                }
            }
            if asked() { Ask { text: with("files.kaydedilmemis_degisiklikler_kaybolsun_mu", &name), yes: t("create.kapat"), onanswer: move |yes| { asked.set(false); if yes { done(); onclose(()) } } } }
        }
    }
}
#[derive(Props, Clone)]
struct PdfProps {
    bytes: Arc<Vec<u8>>,
}
impl PartialEq for PdfProps {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.bytes, &other.bytes)
    }
}
#[allow(non_snake_case)]
fn Pdf(props: PdfProps) -> Element {
    let bytes = props.bytes;
    let address = use_hook(|| platform::address(&bytes, "application/pdf"));
    let mut page = use_signal(|| 0);
    let shown = use_resource(move || platform::pdf_page(bytes.clone(), page()));
    let mut count = use_signal(|| 1);
    use_effect(move || {
        if let Some(Some((_, n))) = &*shown.read() {
            count.set(*n)
        }
    });
    let gone = address.clone();
    use_drop(move || {
        if let Some(a) = &gone {
            platform::forget_address(a)
        }
    });
    if let Some(address) = address {
        return rsx! { iframe { class: "pdf-frame", src: "{address}", title: "PDF" } };
    }
    rsx! {
        div { class: "row",
            button { class: "btn small", disabled: page() == 0, aria_label: either("Önceki sayfa", "Previous page"), onclick: move |_| page -= 1, Icon { d: icon::BACK } }
            span { class: "muted", {format!("{} / {count}", page() + 1)} }
            button { class: "btn small", disabled: page() + 1 >= count(), aria_label: either("Sonraki sayfa", "Next page"), onclick: move |_| page += 1, Icon { d: icon::FORWARD } }
        }
        match &*shown.read() {
            Some(Some((picture, _))) => rsx! { img { class: "pdf-page", src: "{picture}", alt: format!("{}", page() + 1) } },
            Some(None) => rsx! { p { class: "error", {t("expense-import.belge_okunamadi")} } },
            None => rsx! { p { class: "hint", {t("files.yukleniyor")} } },
        }
    }
}
/// The rest of something long.
#[component]
fn More(shown: Signal<usize>, all: usize) -> Element {
    rsx! { if all > shown() { button { class: "btn", onclick: move |_| shown += PAGE, {either("Devamını göster", "Show more")} {format!(" ({})", all - shown())} } } }
}
#[component]
fn Words(lines: Rc<Vec<Line>>, writing: bool, changed: Signal<BTreeMap<usize, String>>) -> Element {
    let shown = use_signal(|| PAGE);
    let now = |i: usize, line: &Line| {
        changed
            .read()
            .get(&i)
            .cloned()
            .unwrap_or_else(|| line.text())
    };
    rsx! {
        if lines.is_empty() { p { class: "hint", {t("expense-import.belgede_okunabilir_metin_bulunamadi")} } }
        div { class: "doc-lines",
            for (i, line) in lines.iter().enumerate().take(shown()) {
                div { key: "{i}",
                    if line.slide() > 0 && (i == 0 || lines[i - 1].slide() != line.slide()) { h3 { class: "slide-n", {either("Slayt", "Slide")} " {line.slide()}" } }
                    if writing {
                        textarea { rows: (line.text().chars().count() / 80 + 1).to_string(), value: now(i, line), aria_label: "{i + 1}", oninput: { let was = line.text(); move |e: FormEvent| { let v = e.value(); if v == was { changed.write().remove(&i); } else { changed.write().insert(i, v); } } } }
                    } else { p { class: if line.heading { "doc-heading" }, {now(i, line)} } }
                }
            }
        }
        More { shown, all: lines.len() }
    }
}
/// Wider than this nobody reads; Excel shows the rest.
const COLUMNS: usize = 60;
#[component]
fn Tables(book: Signal<Option<Workbook>>, writing: bool) -> Element {
    let mut at = use_signal(|| 0);
    let mut shown = use_signal(|| PAGE);
    let mut chosen = use_signal(|| (0, 0));
    let mut typed = use_signal(|| None::<String>);
    // What was typed counts as soon as one goes on to another cell.
    let mut choose = move |next: (usize, usize)| {
        if let Some(text) = typed.take()
            && let Some(b) = book.write().as_mut()
        {
            b.set(at(), chosen(), &text);
        }
        chosen.set(next);
    };
    let read = book.read();
    let Some(b) = read.as_ref() else {
        return rsx! {};
    };
    let Some(table) = b.sheets.get(at()) else {
        return rsx! {};
    };
    // Some room to write in
    let more = if writing { 3 } else { 0 };
    let (height, width) = (table.height + more, (table.width + more).min(COLUMNS));
    let here = chosen();
    let fixed = b.is_fixed(at(), here);
    let name = format!("{}{}", letters(here.1), here.0 + 1);
    let open = (0..height.min(shown())).any(|r| (0..width).any(|c| b.shown(at(), (r, c)).1));
    rsx! {
        if b.sheets.len() > 1 { div { class: "chips", for (i, s) in b.sheets.iter().enumerate() { button { key: "{i}", class: if i == at() { "chip on" } else { "chip" }, onclick: move |_| { choose((0, 0)); at.set(i); shown.set(PAGE) }, "{s.name}" } } } }
        if writing {
            div { class: "invite-row", b { class: "cell-name", "{name}" }
                if fixed { p { class: "hint", {either("Bu hücre bir tablonun ya da dizinin parçası. Yalnızca Excel’de değiştirilebilir.", "This cell is part of a table or an array. Only Excel can change it.")} } }
                else { crate::ui::Line { key: "{name}", value: typed().unwrap_or_else(|| b.content(at(), here)), hint: t("files.formul"), first: true, oninput: move |v| typed.set(Some(v)), onenter: move |()| choose((here.0 + 1, here.1)) } }
            }
        }
        div { class: "sheet-table",
            table {
                thead { tr { th {} for c in 0..width { th { key: "{c}", {letters(c)} } } } }
                tbody { for r in 0..height.min(shown()) { tr { key: "{r}", th { "{r + 1}" }
                    for c in 0..width {
                        {
                            let (text, open) = b.shown(at(), (r, c));
                            let mut class = vec![];
                            if b.is_number(at(), (r, c)) { class.push("num") }
                            if writing && here == (r, c) { class.push("here") }
                            let text = if open { format!("≈ {text}") } else { text };
                            rsx! { td { key: "{c}", class: class.join(" "), onclick: move |_| if writing { choose((r, c)) }, "{text}" } }
                        }
                    }
                } } }
            }
        }
        More { shown, all: height }
        if open { p { class: "hint", {t("files.excel_hesaplar")} } }
        if table.width > COLUMNS { p { class: "hint", {either("Yalnızca ilk 60 sütun gösteriliyor.", "Only the first 60 columns are shown.")} } }
    }
}
