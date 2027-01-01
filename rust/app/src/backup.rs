//! Backups: every record this account can read, opened, and the files they show, in one ZIP (backup.json,
//! attachments/<place>/<id>.json and .bin), the web client's format (web/src/backup.ts).
use crate::{
    language::{self, t, with, with_two},
    notes::title_of,
    plan::{
        dates::{iso, parse, today},
        items::{folder, is_todo, on, words},
    },
    platform,
    session::Account,
    ui::{Icon, Sheet, icon},
};
use chrono::Local;
use dioxus::prelude::*;
use reminote_client::{
    Client, Doc, Place,
    files::{File, Meta},
    merge::attachment_ids,
};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read, Write},
    rc::Rc,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// The trash is a holding place, not data of its own.
const KINDS: [(&str, &str); 17] = [
    ("notes", "trash.notlar"),
    ("shopping", "trash.alisveris"),
    ("fridge", "trash.buzdolabi"),
    ("expenses", "trash.harcamalar"),
    ("recipes", "trash.tarifler"),
    ("captures", "trash.hizli_kayitlar"),
    ("plans", "trash.planlama"),
    ("counters", "trash.gun_sayaclari"),
    ("habits", "trash.aliskanliklar"),
    ("budgets", "trash.butceler"),
    ("meals", "trash.yemek_plani"),
    ("templates", "trash.sablonlar"),
    ("docs", "nav.dosyalar"),
    ("focus", "trash.odak"),
    ("comments", "comments.yorumlar"),
    ("layouts", "layouts.duzenler"),
    ("products", "barcode.urunler"),
];
type Records = BTreeMap<String, Vec<Doc>>;

fn space(d: &Doc) -> Option<String> {
    Some(words(d, "_space"))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn shown(coll: &str, d: &Doc) -> Vec<String> {
    if coll == "docs" {
        return d
            .get("attachment")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .into_iter()
            .collect();
    }
    attachment_ids(words(d, "content"))
        .into_iter()
        .map(str::to_owned)
        .collect()
}
/// A record as it goes into a backup: without what is only for this device, its space as `space`.
fn outward(d: &Doc) -> Doc {
    let mut out: Doc = d
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.insert("space".into(), space(d).into());
    out
}
fn backup(records: &Records) -> Value {
    let all: Map<String, Value> = records
        .iter()
        .map(|(name, list)| (name.clone(), list.iter().map(outward).collect()))
        .collect();
    json!({"app": "reminote", "version": 1, "exported_at": iso(Local::now()), "collections": all})
}
/// Why a file cannot be read, as the key of a text.
type Reason = &'static str;
fn read_backup(text: &str) -> Result<(String, Records), Reason> {
    const NONE: Reason = "trash.gecersiz_yedek";
    let b: Value = serde_json::from_str(text).map_err(|_| NONE)?;
    let (Some("reminote"), Some(all)) = (b["app"].as_str(), b["collections"].as_object()) else {
        return Err(NONE);
    };
    if b["version"].as_f64().is_none_or(|v| v > 1.) {
        return Err("trash.yedek_yeni_surum");
    }
    let is_id = |id: &str| {
        (1..=128).contains(&id.len())
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    };
    let mut records = Records::new();
    for (name, list) in all.iter().filter(|a| KINDS.iter().any(|k| k.0 == a.0)) {
        let list: Vec<Doc> = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
            .filter(|d| is_id(words(d, "id")))
            .cloned()
            .collect();
        if !list.is_empty() {
            records.insert(name.clone(), list);
        }
    }
    Ok((
        words(b.as_object().expect("an object"), "exported_at").into(),
        records,
    ))
}
#[derive(Debug, PartialEq)]
enum Merge {
    Add,
    Replace,
    Skip,
}
/// The copy here goes only when the backup's is newer.
fn merge(here: Option<&Doc>, theirs: &Doc) -> Merge {
    let Some(here) = here else { return Merge::Add };
    match (
        parse(words(here, "updated_at")),
        parse(words(theirs, "updated_at")),
    ) {
        (None, Some(_)) => Merge::Replace,
        (Some(mine), Some(theirs)) if theirs > mine => Merge::Replace,
        _ => Merge::Skip,
    }
}
/// What is picked to be read: a ZIP, or the plain JSON of earlier versions.
#[derive(Clone)]
struct Opened {
    at: String,
    records: Rc<Records>,
    zip: Option<Rc<Vec<u8>>>,
}
impl PartialEq for Opened {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.records, &other.records)
    }
}
fn part(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(zip)).ok()?;
    let mut bytes = vec![];
    archive.by_name(name).ok()?.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}
fn open(bytes: Vec<u8>) -> Result<Opened, Reason> {
    let zip = bytes.starts_with(b"PK");
    let json = if zip {
        part(&bytes, "backup.json").ok_or("trash.gecersiz_yedek")?
    } else {
        bytes.clone()
    };
    let (at, records) = read_backup(&String::from_utf8_lossy(&json))?;
    if records.is_empty() {
        return Err("trash.yedek_bos");
    }
    Ok(Opened {
        at,
        records: Rc::new(records),
        zip: zip.then(|| Rc::new(bytes)),
    })
}
impl Opened {
    fn file(&self, space: Option<&str>, id: &str) -> Option<File> {
        let (zip, path) = (
            self.zip.as_ref()?,
            format!("attachments/{}/{id}", space.unwrap_or("me")),
        );
        let mut meta: Meta = serde_json::from_slice(&part(zip, &format!("{path}.json"))?).ok()?;
        meta.id = id.into();
        Some(File {
            meta,
            bytes: part(zip, &format!("{path}.bin"))?,
        })
    }
    async fn bring(&self, client: &Client) -> [usize; 4] {
        let mut counts = [0; 4];
        for (name, list) in &*self.records {
            let here: BTreeMap<String, Doc> = client
                .records(name)
                .into_iter()
                .map(|d| (words(&d, "id").to_owned(), d))
                .collect();
            let spaces: BTreeSet<String> = client
                .spaces()
                .into_iter()
                .filter(|s| s.takes(name))
                .map(|s| s.id)
                .collect();
            for d in list {
                let from = Some(words(d, "space")).filter(|s| !s.is_empty());
                let old = here.get(words(d, "id"));
                let what = merge(old, d);
                // The newer copy goes where the record is already: it is not doubled in another space.
                let to: Place = old
                    .map_or_else(
                        || from.filter(|s| spaces.contains(*s)).map(str::to_owned),
                        space,
                    )
                    .into();
                let fine = what == Merge::Skip || self.put(client, name, d, from, &to).await;
                counts[if fine { what as usize } else { 3 }] += 1;
            }
        }
        counts
    }
    async fn put(
        &self,
        client: &Client,
        name: &str,
        d: &Doc,
        from: Option<&str>,
        to: &Place,
    ) -> bool {
        for id in shown(name, d) {
            let there = client.files_in(to).await.is_ok_and(|f| f.contains(&id));
            let brought = there
                || match self.file(from, &id) {
                    Some(f) => client.store_file(f.meta, &f.bytes, to).await.is_ok(),
                    None => false,
                };
            // A note is worth having without its pictures, a file is nothing without its contents.
            if !brought && name == "docs" {
                return false;
            }
        }
        let mut record: Doc = d
            .iter()
            .filter(|(k, _)| *k != "space" && !k.starts_with('_'))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if let Place::Space(s) = to {
            record.insert("_space".into(), s.as_str().into());
        }
        client.save(name, record, to).is_ok()
    }
}
fn markdown(mut notes: Vec<Doc>) -> String {
    notes.sort_by(|a, b| words(b, "updated_at").cmp(words(a, "updated_at")));
    let parts: Vec<String> = notes
        .iter()
        .map(|n| {
            let tick = match (is_todo(n), on(n, "is_done")) {
                (true, true) => "[x] ",
                (true, false) => "[ ] ",
                _ => "",
            };
            let tags: Vec<String> = n
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|t| format!("#{t}"))
                .collect();
            let about: Vec<String> = [
                folder(n).map(|f| format!("**{}:** {f}", t("trash.klasor"))),
                (!tags.is_empty())
                    .then(|| format!("**{}:** {}", t("trash.etiketler"), tags.join(" "))),
            ]
            .into_iter()
            .flatten()
            .collect();
            let text = [
                format!("## {tick}{}", title_of(n)),
                about.join("  \n"),
                words(n, "content").trim().to_owned(),
            ];
            text.into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
                + "\n"
        })
        .collect();
    parts.join("\n---\n\n")
}
/// The ZIP, and how many files could not be had.
async fn pack(client: &Client, mut say: impl FnMut(String)) -> Result<(Vec<u8>, usize), String> {
    let wrong = |e: &dyn std::fmt::Display| e.to_string();
    let records: Records = KINDS
        .iter()
        .map(|k| (k.0.to_owned(), client.records(k.0)))
        .filter(|r| !r.1.is_empty())
        .collect();
    let files: BTreeSet<(Option<String>, String)> = records
        .iter()
        .flat_map(|(name, list)| {
            list.iter()
                .flat_map(move |d| shown(name, d).into_iter().map(|id| (space(d), id)))
        })
        .collect();
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    let packed = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let as_is = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let text = serde_json::to_vec_pretty(&backup(&records)).map_err(|e| wrong(&e))?;
    let mut add = |name: String, bytes: &[u8], how| -> Result<(), String> {
        zip.start_file(name, how).map_err(|e| wrong(&e))?;
        zip.write_all(bytes).map_err(|e| wrong(&e))
    };
    add("backup.json".into(), &text, packed)?;
    let (all, mut missing) = (files.len(), 0);
    for (i, (space, id)) in files.into_iter().enumerate() {
        say(with_two("trash.ekler_hazirlaniyor", i + 1, all));
        let Ok(Some(file)) = client.download(&id, &space.clone().into()).await else {
            missing += 1;
            continue;
        };
        let path = format!("attachments/{}/{id}", space.as_deref().unwrap_or("me"));
        add(
            format!("{path}.json"),
            &serde_json::to_vec(&file.meta.open()).map_err(|e| wrong(&e))?,
            packed,
        )?;
        add(format!("{path}.bin"), &file.bytes, as_is)?;
    }
    Ok((zip.finish().map_err(|e| wrong(&e))?.into_inner(), missing))
}
#[component]
pub fn Backup(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut busy = use_signal(|| false);
    let mut status = use_signal(String::new);
    let mut wrong = use_signal(|| None::<Reason>);
    let mut opened = use_signal(|| None::<Opened>);
    let mut result = use_signal(String::new);
    let offer = move |name: String, mime: &'static str, bytes: Vec<u8>| async move {
        match platform::offer(&name, mime, bytes).await {
            Ok(true) => account.say(t("trash.dosya_kaydedildi")),
            Ok(false) => {}
            Err(_) => account.say(t("trash.disa_aktarilamadi")),
        }
    };
    let export = move |_| async move {
        busy.set(true);
        match pack(&account.client(), |text| status.set(text)).await {
            Ok((zip, missing)) => {
                status.set(if missing > 0 {
                    with("trash.eksik_ekler", missing)
                } else {
                    String::new()
                });
                offer(format!("reminote-{}.zip", today()), "application/zip", zip).await;
            }
            Err(_) => status.set(t("trash.disa_aktarilamadi")),
        }
        busy.set(false);
    };
    let notes = move |_| async move {
        let notes = account.client().records("notes");
        if notes.is_empty() {
            return account.say(t("trash.disa_aktarilacak_not_yok"));
        }
        offer(
            format!("reminote-notes-{}.md", today()),
            "text/markdown",
            markdown(notes).into_bytes(),
        )
        .await;
    };
    let pick = move |_| async move {
        let Some((_, bytes)) = platform::pick(&["zip", "json"], false).await.pop() else {
            return;
        };
        result.set(String::new());
        let read = open(bytes);
        wrong.set(read.as_ref().err().copied());
        opened.set(read.ok());
    };
    let import = move |_| async move {
        let Some(from) = opened() else { return };
        busy.set(true);
        let all = from.records.values().map(Vec::len).sum::<usize>();
        result.set(with_two("trash.ice_aktariliyor", 0, all));
        let [added, replaced, skipped, failed] = from.bring(&account.client()).await;
        let mut text = with_two("trash.ice_aktarma_sonucu", added, replaced)
            .replace("{{p2}}", &skipped.to_string());
        if failed > 0 {
            text += &format!(" {}", with("trash.ice_aktarilamayan", failed));
        }
        result.set(text);
        account.sync(false).await;
        busy.set(false);
    };
    rsx! {
        Sheet { title: t("trash.yedekleme"), class: "wide-sheet backup-dialog", onclose: move |()| if !busy() { onclose(()) },
            p { class: "muted", {t("trash.yedek_aciklama")} }
            p { class: "backup-note", {t("trash.yedek_sifresiz")} }
            div { class: "backup-actions",
                button { class: "btn primary", disabled: busy(), onclick: export, Icon { d: icon::DOWNLOAD } {t("trash.disa_aktar")} }
                button { class: "btn", disabled: busy(), onclick: notes, Icon { d: icon::FILE } {t("trash.notlari_markdown")} }
            }
            if !status().is_empty() { p { class: "backup-status", role: "status", "{status}" } }
            h3 { {t("trash.ice_aktar")} }
            p { class: "muted", {t("trash.ice_aktar_aciklama")} }
            button { class: "btn backup-pick", disabled: busy(), onclick: pick, Icon { d: icon::UPLOAD } {t("trash.yedek_dosyasi_sec")} }
            if let Some(reason) = wrong() { p { class: "backup-error", role: "alert", {t(reason)} } }
            if let Some(from) = opened() {
                if let Some(at) = parse(&from.at) { p { class: "muted", {with("trash.yedek_tarihi", language::plain_day(at.date_naive()))} } }
                ul { class: "backup-counts",
                    for (name, label) in KINDS.into_iter().filter(|k| from.records.contains_key(k.0)) { li { key: "{name}", span { {t(label)} } b { "{from.records[name].len()}" } } }
                }
                p { class: "muted", {t("trash.birlestirme_kurali")} }
                if result().is_empty() { button { class: "btn primary", disabled: busy(), onclick: import, {t("trash.ice_aktar")} } }
            }
            if !result().is_empty() { p { class: "backup-status", role: "status", "{result}" } }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn doc(v: Value) -> Doc {
        v.as_object().unwrap().clone()
    }
    #[test]
    fn there_and_back() {
        let note = doc(
            json!({"id": "a", "title": "Bir", "content": "![x](att:0123456789abcdef01234567)", "_space": "ev", "_lazy": true}),
        );
        let records = Records::from([("notes".to_owned(), vec![note.clone()])]);
        let (_, read) = read_backup(&backup(&records).to_string()).unwrap();
        assert_eq!(
            read["notes"][0],
            doc(json!({"id": "a", "title": "Bir", "content": note["content"], "space": "ev"}))
        );
        assert_eq!(shown("notes", &note), ["0123456789abcdef01234567"]);
        assert_eq!(read_backup("{}"), Err("trash.gecersiz_yedek"));
        assert_eq!(
            read_backup(r#"{"app":"reminote","version":2,"collections":{}}"#),
            Err("trash.yedek_yeni_surum")
        );
        assert!(read_backup(r#"{"app":"reminote","version":1,"collections":{"trash":[{"id":"a"}],"notes":[{"id":"../a"}]}}"#).unwrap().1.is_empty());
    }
    #[test]
    fn the_newer_one_stays() {
        let at = |day: u32| doc(json!({"updated_at": format!("2026-10-{day:02}T10:00:00Z")}));
        assert_eq!(merge(None, &at(1)), Merge::Add);
        assert_eq!(merge(Some(&at(1)), &at(2)), Merge::Replace);
        assert_eq!(
            [
                merge(Some(&at(2)), &at(2)),
                merge(Some(&at(2)), &Doc::new())
            ],
            [Merge::Skip, Merge::Skip]
        );
    }
}
