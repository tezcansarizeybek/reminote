//! Expenses from a receipt or a bank statement (web/src/expense-import.ts). The document is read on this device.
use super::{
    expenses::{EntryEditor, categories, cents},
    money::{SPENDING, guess_category},
    statement::{Receipt, Transaction, receipt, statement, text_of},
};
use crate::{
    amounts::money,
    language::{self, t, with},
    plan::dates::{iso, local},
    platform,
    session::Account,
    ui::{Choice, Field, Icon, Sheet, icon},
};
use chrono::NaiveTime;
use dioxus::prelude::*;
use serde_json::json;

const MOST: usize = 500;
#[component]
pub fn Import(onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut is_statement = use_signal(|| false);
    let mut said = use_signal(String::new);
    let mut bill = use_signal(|| None::<Receipt>);
    let mut rows = use_signal(Vec::<Transaction>::new);
    let pick = move |_| async move {
        let Some((name, bytes)) = platform::pick(&["pdf", "txt", "csv"], false).await.pop() else {
            return;
        };
        said.set(t("expense-import.belge_okunuyor"));
        platform::sleep(std::time::Duration::from_millis(50)).await;
        let text = match text_of(&name, &bytes) {
            Ok(text) => text,
            Err(reason) => return said.set(t(reason)),
        };
        said.set(String::new());
        if is_statement() {
            let found = statement(&text);
            match found.len() {
                0 => said.set(t("expense-import.tarihi_ve_tutari_olan_islem_satiri")),
                n if n > MOST => said.set(t("expense-import.bir_seferde_en_fazla_500_islem")),
                _ => rows.set(found),
            }
        } else {
            let found = receipt(&text);
            if found.amount.is_none() {
                account.say(t(
                    "expense-import.belge_toplami_bulunamadi_tutari_forma_girin",
                ));
            }
            bill.set(Some(found));
        }
    };
    if let Some(bill) = bill() {
        return rsx! { EntryEditor { id: None, income: false, bill, onclose } };
    }
    if !rows().is_empty() {
        return rsx! { Review { rows: rows(), onclose } };
    }
    rsx! {
        Sheet { title: t("expense-import.belge_aktar"), onclose,
            div { class: "seg",
                for (is, label) in [(false, "expense-import.fis_veya_fatura"), (true, "expense-import.banka_veya_kart_ekstresi")] { button { r#type: "button", class: if is_statement() == is { "on" }, aria_pressed: is_statement() == is, onclick: move |_| is_statement.set(is), {t(label)} } }
            }
            p { class: "hint", {language::either("PDF, TXT ve CSV okunur; belge bu cihazdan çıkmaz. Fotoğraftan yazı okuma bu uygulamada henüz yok.", "PDF, TXT and CSV are read; the document stays on this device. This app does not read text from photos yet.")} }
            p { class: "hint", role: "status", "{said}" }
            div { class: "row foot", span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", onclick: pick, Icon { d: icon::UPLOAD } {t("expense-import.belgeyi_oku")} }
            }
        }
    }
}
/// What is about to be saved of one row.
#[derive(Clone, PartialEq)]
struct Row {
    of: Transaction,
    /// Saved on an earlier occasion.
    known: bool,
    on: bool,
    open: bool,
    about: String,
    amount: String,
    /// Empty: by the name.
    category: String,
}
fn is_spending(r: &Transaction, negative: bool) -> bool {
    !r.incoming && (r.amount < 0.) == negative
}
#[component]
fn Review(rows: Vec<Transaction>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    // A card's statement has what was spent as it is, a bank's with a minus before it.
    let mut negative =
        use_signal(|| rows.iter().filter(|r| r.amount < 0.).count() * 2 > rows.len());
    let mut list = use_signal(|| {
        rows.iter()
            .map(|r| {
                let known = account.client().record("expenses", &r.id).is_some();
                Row {
                    known,
                    on: !known && !r.transfer && is_spending(r, negative()),
                    open: false,
                    about: r.about.clone(),
                    amount: format!("{}", r.amount.abs()),
                    category: String::new(),
                    of: r.clone(),
                }
            })
            .collect::<Vec<_>>()
    });
    let mut said = use_signal(String::new);
    let turn = move |to: String| {
        negative.set(to == "negative");
        for r in list.write().iter_mut() {
            r.on = !r.known && !r.of.transfer && is_spending(&r.of, negative());
        }
    };
    let save = move |_| {
        let chosen: Vec<(usize, Row)> = list()
            .into_iter()
            .enumerate()
            .filter(|r| r.1.on && !r.1.known)
            .collect();
        if chosen.is_empty() {
            return said.set(t("expense-import.kaydedilecek_islemleri_secin"));
        }
        if let Some((i, _)) = chosen
            .iter()
            .find(|(_, r)| r.about.trim().is_empty() || cents(&r.amount).is_none())
        {
            list.write()[*i].open = true;
            return said.set(t(
                "expense-import.secilen_islemlerin_aciklamasi_ve_gecerli_bir",
            ));
        }
        let mut saved = 0;
        for (i, r) in &chosen {
            let note = r.about.trim();
            let category = if !r.category.is_empty() {
                r.category.as_str()
            } else if is_spending(&r.of, negative()) {
                guess_category(note)
            } else {
                "otherIncome"
            };
            let at = local(
                r.of.day
                    .and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default()),
            );
            let doc = json!({"id": r.of.id, "spent_at": iso(at), "amount": cents(&r.amount), "category": category, "currency": r.of.currency, "note": note});
            if !account.put_in(
                "expenses",
                doc.as_object().cloned().unwrap_or_default(),
                account.place("expenses"),
            ) {
                return said.set(with(
                    "expense-import.islem_kaydedildi_kalanlari_tekrar_deneyebilirsiniz",
                    saved,
                ));
            }
            (list.write()[*i].known, saved) = (true, saved + 1);
        }
        account.say(with("expense-import.islem_kaydedildi", saved));
        onclose(());
    };
    let directions = vec![
        (
            "positive".to_owned(),
            t("expense-import.pozitif_tutarlar_kredi_karti"),
        ),
        (
            "negative".to_owned(),
            t("expense-import.negatif_tutarlar_banka_hesabi"),
        ),
    ];
    let count = list().iter().filter(|r| r.on).count();
    rsx! {
        Sheet { title: t("expense-import.ekstreyi_gozden_gecir"), class: "wide-sheet", onclose,
            Choice { label: t("expense-import.harcama_isareti"), value: if negative() { "negative" } else { "positive" }, options: directions, onchoose: turn }
            div { class: "statement-list",
                for (i, r) in list().into_iter().enumerate() {
                    div { key: "{r.of.id}", class: "statement-row",
                        label { class: "check-row",
                            input { r#type: "checkbox", checked: r.on, disabled: r.known, oninput: move |e| list.write()[i].on = e.checked() }
                            span { class: "grow", b { "{r.about}" }
                                small { {language::short_day(r.of.day)} " · " {money(r.of.amount, &r.of.currency)}
                                    if r.known { " " {t("expense-import.daha_once_aktarildi")} } else if r.of.transfer { " · Transfer" } else if r.of.incoming { " " {t("expense-import.gelen_islem")} } }
                            }
                        }
                        if !r.known { button { class: "icon-btn", r#type: "button", aria_label: t("expense-import.duzenle"), aria_expanded: r.open, onclick: move |_| list.write()[i].open ^= true, Icon { d: icon::EDIT } } }
                        if r.open && !r.known { Edit { row: r.clone(), onchange: move |now: Row| list.write()[i] = now } }
                    }
                }
            }
            p { class: "hint", role: "status", "{said}" }
            div { class: "row foot", span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", onclick: save, {t("expense-import.secilenleri_kaydet")} " ({count})" }
            }
        }
    }
}
#[component]
fn Edit(row: Row, onchange: EventHandler<Row>) -> Element {
    let (about, amount) = (
        use_signal(|| row.about.clone()),
        use_signal(|| row.amount.clone()),
    );
    let kept = row.clone();
    use_effect(use_reactive!(
        |kept| if kept.about != about() || kept.amount != amount() {
            onchange(Row {
                about: about(),
                amount: amount(),
                ..kept
            });
        }
    ));
    let options = std::iter::once((String::new(), t("expense-import.otomatik")))
        .chain(categories(&SPENDING, ""))
        .collect::<Vec<_>>();
    rsx! {
        div { class: "fields wide",
            Field { label: t("expense-import.aciklama"), value: about }
            Field { label: t("expense-import.tutar"), value: amount, bad: cents(&amount()).is_none() }
            Choice { label: t("expense-import.kategori"), value: row.category.clone(), options, onchoose: move |category| onchange(Row { category, ..row.clone() }) }
        }
    }
}
