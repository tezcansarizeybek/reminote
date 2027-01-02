//! Planning boards: all of them, and one as columns or as a tree.
use super::{
    board::{
        COLORS, after, board_cards, boards, cards, checklist, milestones, percent, positions,
        progress, toggle_item,
    },
    card::{Due, Hard, People, Priority, Time, duration, late, priority},
    dates::local,
    editor::Open,
    items::{assignees, due, on, position, rank, words},
};
use crate::{
    comments::Count,
    home::{Screen, use_add},
    house::stock::finds,
    language::{t, with, with_two},
    menu::{More, use_menu},
    session::Account,
    ui::{Ask, DayField, Held, Icon, Line, Sheet, Who, icon},
};
use chrono::NaiveTime;
use dioxus::prelude::*;
use reminote_client::{Doc, Place};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn id(d: &Doc) -> String {
    words(d, "id").into()
}
fn color(board: &Doc) -> String {
    // It goes into a style: nothing but a colour.
    let c = words(board, "color");
    if c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        c.into()
    } else {
        COLORS[0].into()
    }
}
fn place(d: &Doc) -> Place {
    d.get("_space")
        .and_then(Value::as_str)
        .map_or(Place::Private, |s| Place::Space(s.into()))
}
#[component]
pub fn Bar(percent: usize, #[props(default = "var(--brand)".into())] color: String) -> Element {
    rsx! { span { class: "progress", role: "progressbar", aria_valuenow: "{percent}", span { style: "width:{percent}%;background:{color}" } } }
}
#[component]
pub fn Planning() -> Element {
    let account = use_context::<Account>();
    let screen = use_context::<Screen>();
    let plans = account.records().records("plans");
    match (screen.board)().and_then(|id| {
        plans
            .iter()
            .find(|p| words(p, "type") == "board" && words(p, "id") == id)
            .cloned()
    }) {
        Some(board) => rsx! { Board { board, plans } },
        None => rsx! { Boards { plans } },
    }
}
#[component]
fn Boards(plans: Vec<Doc>) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut editing = use_signal(|| false);
    let me = account.client().uid().unwrap_or_default();
    // Open cards given to me across every board, the most urgent first
    let given = |c: &&Doc| {
        words(c, "type") == "card" && !on(c, "done") && assignees(c).iter().any(|a| a.0 == me)
    };
    let mut mine: Vec<Doc> = plans.iter().filter(given).cloned().collect();
    mine.sort_by_key(|c| (due(c).is_none(), due(c), rank(words(c, "priority"))));
    let count = mine.len();
    use_add(move || editing.set(true));
    rsx! {
        div { class: "page-head",
            h2 { class: "module-heading", {t("planning.panolar")} }
            button { class: "btn primary", onclick: move |_| editing.set(true), Icon { d: icon::PLUS } {t("planning.yeni_pano")} }
        }
        if count > 0 {
            section { class: "my-tasks",
                h3 { {t("tasks.bana_atanan_gorevler")} " " span { class: "count", "{count}" } }
                ul { for c in mine.into_iter().take(12) {
                    li { key: "{id(&c)}", class: if late(&c) { "late" },
                        input { r#type: "checkbox", aria_label: t("planning.tamamlandi"), oninput: { let c = c.clone(); move |_| account.tick("plans", &c, true) } }
                        button { class: "link tree-open", onclick: { let id = id(&c); move |_| screen.editor.set(Some(Open::Card(id.clone()))) }, {words(&c, "title")} }
                        Due { plan: c.clone() } Priority { card: c.clone() } Time { card: c.clone() }
                    }
                } }
            }
        }
        div { class: "board-grid",
            for b in boards(&plans).into_iter().filter(|b| finds(&(screen.query)(), &format!("{} {}", words(b, "title"), words(b, "description")))) {
                {
                    let done = progress(&board_cards(&plans, words(&b, "id")));
                    let columns = milestones(&plans, words(&b, "id"));
                    let next = columns.iter().filter(|m| !on(m, "done") && due(m).is_some()).min_by_key(|m| due(m)).cloned();
                    let (key, tint) = (id(&b), color(&b));
                    rsx! { article { key: "{key}", class: "board-tile", tabindex: "0", style: "--c:{tint}", onclick: move |_| screen.board.set(Some(key.clone())),
                        h3 { span { class: "title", {words(&b, "title")} } }
                        if !words(&b, "description").is_empty() { p { {words(&b, "description")} } }
                        Bar { percent: percent(done), color: "var(--c)" }
                        div { class: "meta",
                            span { {with_two("planning.kart_sayisi", done.0, done.1)} } span { {with("planning.tas_sayisi", columns.len())} }
                            if let Some(m) = next { span { {words(&m, "title")} " " Due { plan: m.clone() } } }
                        }
                    } }
                }
            }
        }
        if boards(&plans).is_empty() && account.client().is_ready() { p { class: "hint", {t("planning.henuz_pano_yok")} } }
        if editing() { BoardEditor { board: None, onclose: move |_| editing.set(false) } }
    }
}
#[component]
fn BoardEditor(board: Option<Doc>, onclose: EventHandler<()>) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let old = use_hook(|| board.clone().unwrap_or_default());
    let mut title = use_signal(|| words(&old, "title").to_owned());
    let mut about = use_signal(|| words(&old, "description").to_owned());
    let mut tint = use_signal(|| color(&old));
    let mut asked = use_signal(|| false);
    let (is_new, key) = (board.is_none(), id(&old));
    let here = words(&old, "_space").to_owned();
    let who = use_signal(|| {
        if is_new {
            account.place("plans")
        } else {
            Some(here.clone()).filter(|s| !s.is_empty())
        }
    });
    let question = with("planning.pano_silinsin_mi", words(&old, "title"));
    let save = move |_| {
        if title().trim().is_empty() {
            return;
        }
        let mut doc = if is_new {
            json!({"type": "board", "owner": account.client().uid().unwrap_or_default()})
                .as_object()
                .cloned()
                .unwrap_or_default()
        } else {
            old.clone()
        };
        for (key, value) in [
            ("title", title().trim().to_owned()),
            ("description", about().trim().to_owned()),
            ("color", tint()),
        ] {
            doc.insert(key.into(), value.into());
        }
        let to = Place::from(who());
        // Everything on it goes along.
        if !is_new && to != place(&doc) {
            for p in account
                .client()
                .records("plans")
                .into_iter()
                .filter(|p| words(p, "board_id") == id(&doc))
            {
                account.save("plans", p, &to);
            }
        }
        let kept = account.save_as("plans", doc, &to);
        if is_new && let Some(id) = kept {
            screen.board.set(Some(id));
        }
        onclose(());
    };
    let remove = move |yes: bool| {
        asked.set(false);
        if yes {
            let client = account.client();
            for p in client
                .records("plans")
                .iter()
                .filter(|p| words(p, "board_id") == key)
            {
                account.remove("plans", words(p, "id"));
            }
            account.remove("plans", &key);
            screen.board.set(None);
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t(if is_new { "planning.yeni_pano" } else { "planning.panoyu_duzenle" }), onclose,
            label { class: "field", {t("planning.baslik")} input { r#type: "text", value: "{title}", oninput: move |e| title.set(e.value()) } }
            label { class: "field", {t("planning.aciklama")} textarea { rows: "3", value: "{about}", oninput: move |e| about.set(e.value()) } }
            div { class: "colors", role: "group", aria_label: t("planning.renk"),
                for c in COLORS { button { key: "{c}", r#type: "button", class: if tint() == c { "on" }, aria_label: c, aria_pressed: tint() == c, style: "background:{c}", onclick: move |_| tint.set(c.into()) } }
            }
            Who { coll: "plans", value: who }
            div { class: "row foot",
                if !is_new { button { class: "btn danger", onclick: move |_| asked.set(true), {t("notes.sil")} } }
                span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", onclick: save, {t("ai.kaydet")} }
            }
            if asked() { Ask { text: question, yes: t("notes.sil"), onanswer: remove } }
        }
    }
}
#[component]
fn MilestoneEditor(
    milestone: Option<Doc>,
    board: Doc,
    #[props(default)] columns: Vec<Doc>,
    onclose: EventHandler<()>,
) -> Element {
    let account = use_context::<Account>();
    let old = use_hook(|| milestone.clone().unwrap_or_default());
    let at = due(&old);
    let mut title = use_signal(|| words(&old, "title").to_owned());
    let mut day = use_signal(|| at.map(|d| d.date_naive()));
    let mut done = use_signal(|| on(&old, "done"));
    let mut asked = use_signal(|| false);
    let (is_new, key) = (milestone.is_none(), id(&old));
    let inside = if is_new {
        vec![]
    } else {
        cards(&account.client().records("plans"), &key)
    };
    let question = if inside.is_empty() {
        t("ui.silinsin_mi")
    } else {
        with("planning.kilometre_tasi_ve_kart_silinsin_mi", inside.len())
    };
    let save = move |_| {
        if title().trim().is_empty() {
            return;
        }
        let mut doc = old.clone();
        if is_new {
            doc.insert("type".into(), "milestone".into());
            doc.insert("board_id".into(), id(&board).into());
            // It belongs at the end, which only says something once the others have a place.
            let order: Vec<_> = columns
                .iter()
                .map(|m| (id(m), position(m)))
                .chain([(String::new(), None)])
                .collect();
            for (key, new) in positions(&order, "") {
                match columns.iter().find(|m| words(m, "id") == key) {
                    Some(m) => {
                        let mut m = m.clone();
                        m.insert("position".into(), json!(new));
                        account.put("plans", m);
                    }
                    None => drop(doc.insert("position".into(), json!(new))),
                }
            }
        }
        doc.insert("title".into(), title().trim().into());
        if day() != at.map(|d| d.date_naive()) {
            let noon = NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default();
            doc.insert(
                "due_at".into(),
                day().map_or(Value::Null, |d| {
                    super::dates::iso(local(d.and_time(noon))).into()
                }),
            );
        }
        doc.insert("done".into(), done().into());
        account.save("plans", doc, &place(&board));
        onclose(());
    };
    let remove = move |yes: bool| {
        asked.set(false);
        if yes {
            inside
                .iter()
                .for_each(|c| account.remove("plans", words(c, "id")));
            account.remove("plans", &key);
            onclose(());
        }
    };
    rsx! {
        Sheet { title: t(if is_new { "planning.yeni_kilometre_tasi" } else { "planning.kilometre_tasini_duzenle" }), onclose,
            label { class: "field", {t("planning.baslik")} Line { value: title(), hint: t("planning.orn_tasarim"), oninput: move |v| title.set(v) } }
            div { class: "fields", DayField { label: t("planning.hedef_tarih"), value: day(), onchoose: move |d| day.set(d) } }
            if !is_new { label { class: "check-row", input { r#type: "checkbox", checked: done(), oninput: move |_| done.toggle() } {t("planning.tamamlandi")} } }
            div { class: "row foot",
                if !is_new { button { class: "btn danger", onclick: move |_| asked.set(true), {t("notes.sil")} } }
                span { class: "spacer" }
                button { class: "btn", onclick: move |_| onclose(()), {t("ai.vazgec")} }
                button { class: "btn primary", onclick: save, {t("ai.kaydet")} }
            }
            if asked() { Ask { text: question, yes: t("notes.sil"), onanswer: remove } }
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Open,
    Mine,
    Late,
}
#[derive(Clone, PartialEq)]
enum Editing {
    Board,
    NewMilestone,
    Milestone(Doc),
}
#[component]
fn Board(board: Doc, plans: Vec<Doc>) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let mut filter = use_signal(|| Filter::All);
    let mut editing = use_signal(|| None::<Editing>);
    let held = use_context_provider(Held::new);
    let tree = (screen.tree)();
    let me = account.client().uid().unwrap_or_default();
    let all = board_cards(&plans, words(&board, "id"));
    let (done, columns) = (progress(&all), milestones(&plans, words(&board, "id")));
    let given = |c: &Doc| assignees(c).iter().any(|a| a.0 == me);
    let wanted = |c: &Doc| {
        finds(
            &(screen.query)(),
            &format!("{} {}", words(c, "title"), words(c, "content")),
        ) && match filter() {
            Filter::All => true,
            Filter::Open => !on(c, "done"),
            Filter::Mine => given(c),
            Filter::Late => late(c),
        }
    };
    // Open cards and hours per person
    let mut load: BTreeMap<String, (String, usize, f64)> = BTreeMap::new();
    for c in all.iter().filter(|c| !on(c, "done")) {
        for (uid, email) in assignees(c) {
            let row = load.entry(uid).or_insert((email, 0, 0.));
            row.1 += 1;
            row.2 += c
                .get("estimate_min")
                .and_then(Value::as_f64)
                .unwrap_or_default();
        }
    }
    let lists: Vec<(Doc, Vec<Doc>)> = columns
        .iter()
        .map(|m| (m.clone(), cards(&plans, words(m, "id"))))
        .collect();
    // Puts the held card before another one, or at the end of a column.
    let put = {
        let plans = plans.clone();
        move |place: String| {
            let Some(moved) = held.put(&place) else {
                return;
            };
            let (column, before) = place.split_once('/').unwrap_or((&place, ""));
            let Some(card) = plans.iter().find(|p| words(p, "id") == moved) else {
                return;
            };
            let mut order: Vec<_> = cards(&plans, column)
                .iter()
                .map(|c| (id(c), position(c)))
                .filter(|c| c.0 != moved)
                .collect();
            let at = order
                .iter()
                .position(|c| c.0 == before)
                .unwrap_or(order.len());
            // In another column its old place says nothing.
            order.insert(
                at,
                (
                    moved.clone(),
                    position(card).filter(|_| words(card, "milestone_id") == column),
                ),
            );
            let places = positions(&order, &moved);
            for p in plans.iter().filter(|p| words(p, "type") == "card") {
                let new = places.iter().find(|n| n.0 == words(p, "id")).map(|n| n.1);
                let other = words(p, "id") == moved && words(p, "milestone_id") != column;
                if new.is_none() && !other {
                    continue;
                }
                let mut p = p.clone();
                if let Some(new) = new {
                    p.insert("position".into(), json!(new));
                }
                p.insert(
                    "milestone_id".into(),
                    if other {
                        column.into()
                    } else {
                        words(&p, "milestone_id").into()
                    },
                );
                account.put("plans", p);
            }
        }
    };
    let pct = percent(done);
    rsx! {
        div { class: "plan-head", style: "--c:{color(&board)}",
            button { class: "btn", aria_label: t("planning.panolar"), onclick: move |_| screen.board.set(None), Icon { d: icon::BACK } }
            div { class: "grow",
                h2 { {words(&board, "title")} }
                if !words(&board, "description").is_empty() { p { {words(&board, "description")} } }
                div { class: "plan-progress", Bar { percent: pct, color: "var(--c)" } span { {with_two("planning.kart_sayisi", done.0, done.1)} " · %{pct}" } }
            }
            div { class: "seg", role: "group",
                button { class: if !tree { "on" }, aria_pressed: !tree, onclick: move |_| screen.tree.set(false), Icon { d: icon::KANBAN } span { {t("planning.pano")} } }
                button { class: if tree { "on" }, aria_pressed: tree, onclick: move |_| screen.tree.set(true), Icon { d: icon::TREE } span { {t("planning.agac")} } }
            }
            button { class: "btn", aria_label: t("expense-import.duzenle"), onclick: move |_| editing.set(Some(Editing::Board)), Icon { d: icon::EDIT } }
        }
        div { class: "chips plan-filter", role: "group", aria_label: t("tasks.filtre"),
            for (f, label) in [(Filter::All, "tasks.tumu"), (Filter::Open, "tasks.acik"), (Filter::Mine, "tasks.bana_atanan"), (Filter::Late, "tasks.geciken")] {
                button { class: if filter() == f { "chip on" } else { "chip" }, aria_pressed: filter() == f, onclick: move |_| filter.set(f), {t(label)} }
            }
            for (uid, (email, n, minutes)) in load {
                span { key: "{uid}", class: "load", People { people: vec![(uid.clone(), email)], me: me.clone() } "{n}" if minutes > 0. { " · " {duration(minutes)} } }
            }
        }
        if tree {
            ul { class: "tree",
                for (m, list) in lists {
                    {
                        let all = progress(&list);
                        rsx! { li { key: "{id(&m)}", div { class: "branch",
                            div { class: "tree-head",
                                button { class: if on(&m, "done") { "link tree-title done" } else { "link tree-title" }, onclick: { let m = m.clone(); move |_| editing.set(Some(Editing::Milestone(m.clone()))) }, {words(&m, "title")} }
                                Due { plan: m.clone() }
                                span { class: "tree-pct", Bar { percent: if on(&m, "done") { 100 } else { percent(all) } } "{all.0}/{all.1}" }
                            }
                            ul {
                                if list.is_empty() { li { class: "tree-empty", {t("planning.kart_yok")} } }
                                for c in list.iter().filter(|c| wanted(c)) { Leaf { key: "{id(c)}", card: c.clone() } }
                                li { class: "tree-add", QuickCard { milestone: m.clone(), last: after(&list) } }
                            }
                        } } }
                    }
                }
            }
            button { class: "btn", onclick: move |_| editing.set(Some(Editing::NewMilestone)), Icon { d: icon::PLUS } {t("planning.kilometre_tasi_ekle")} }
        } else {
            div { class: "board", onmousedown: move |_| held.press(), onmouseup: move |_| held.let_go(), div { class: "board-row",
                for (m, list) in lists {
                    {
                        let (all, key) = (progress(&list), id(&m));
                        let (into, over) = (key.clone(), key.clone());
                        let put_here = put.clone();
                        rsx! { section { key: "{key}", class: if on(&m, "done") { "column done" } else if held.is_over(&key) { "column drop" } else { "column" },
                            onmousemove: move |_| held.pass(&over), onmouseup: move |_| put_here(into.clone()),
                            header { class: "col-head", div { class: "grow",
                                h3 { onclick: { let m = m.clone(); move |_| editing.set(Some(Editing::Milestone(m.clone()))) }, {words(&m, "title")} }
                                div { class: "col-meta", Due { plan: m.clone() } span { "{all.0}/{all.1}" } }
                                Bar { percent: if on(&m, "done") { 100 } else { percent(all) } }
                            } }
                            div { class: "col-cards",
                                for c in list.iter().filter(|c| wanted(c)).cloned() {
                                    Card { key: "{id(&c)}", card: c, me: me.clone(), onput: { let put = put.clone(); move |place| put(place) } }
                                }
                            }
                            QuickCard { milestone: m.clone(), last: after(&list) }
                        } }
                    }
                }
                button { class: "add-column", onclick: move |_| editing.set(Some(Editing::NewMilestone)), Icon { d: icon::PLUS } {t("planning.kilometre_tasi_ekle")} }
            } }
            if columns.is_empty() { p { class: "hint", {t("planning.ilk_kilometre_tasini_ekleyin")} } }
        }
        match editing() {
            Some(Editing::Board) => rsx! { BoardEditor { board: board.clone(), onclose: move |_| editing.set(None) } },
            Some(Editing::NewMilestone) => rsx! { MilestoneEditor { milestone: None, board: board.clone(), columns: columns.clone(), onclose: move |_| editing.set(None) } },
            Some(Editing::Milestone(m)) => rsx! { MilestoneEditor { milestone: m, board: board.clone(), onclose: move |_| editing.set(None) } },
            None => rsx! {},
        }
    }
}
#[component]
fn Card(card: Doc, me: String, onput: EventHandler<String>) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let held = use_context::<Held>();
    let (key, done) = (id(&card), on(&card, "done"));
    let here = format!("{}/{key}", words(&card, "milestone_id"));
    let (over, into, hold, open) = (here.clone(), here.clone(), key.clone(), key.clone());
    let text = words(&card, "content").to_owned();
    let shown = crate::plan::tasks::beginning(&text, 180);
    let items = checklist(&text);
    let ticked = items.iter().filter(|i| i.1).count();
    let marks = [
        ("done", done),
        ("late", late(&card)),
        ("drag-source", held.holds(&key)),
        ("before", held.is_over(&here) && !held.holds(&key)),
    ];
    let class = marks
        .iter()
        .filter(|m| m.1)
        .fold(format!("plan-card prio-{}", priority(&card)), |all, m| {
            all + " " + m.0
        });
    let edit = {
        let id = key.clone();
        use_callback(move |()| screen.editor.set(Some(Open::Card(id.clone()))))
    };
    let menu = use_menu("plans", key.clone(), edit, None);
    rsx! {
        article { class, tabindex: "0", oncontextmenu: menu,
            onmousedown: move |e| held.take_up(&e, &hold),
            onmousemove: move |e| { e.stop_propagation(); held.pass(&over) },
            onmouseup: move |e| { e.stop_propagation(); onput(into.clone()) },
            onclick: move |_| if held.is_click() { screen.editor.set(Some(Open::Card(open.clone()))) },
            div { class: "plan-card-top",
                input { r#type: "checkbox", checked: done, aria_label: t("planning.tamamlandi"), onclick: move |e| e.stop_propagation(),
                    oninput: { let card = card.clone(); move |_| account.tick("plans", &card, !done) } }
                span { class: "title", {words(&card, "title")} }
                More { coll: "plans", id: key.clone(), onedit: edit }
            }
            if items.is_empty() && !shown.is_empty() { div { class: "md", "{shown}" } }
            div { class: "meta",
                Due { plan: card.clone() } Priority { card: card.clone() } Hard { card: card.clone() } Time { card: card.clone() }
                if !items.is_empty() { span { class: "tree-count", "☑ {ticked}/{items.len()}" } }
                span { class: "grow" }
                Count { id: words(&card, "id").to_owned() }
                People { people: assignees(&card), me }
            }
        }
    }
}
/// A card in the tree, with its checklist.
#[component]
fn Leaf(card: Doc) -> Element {
    let account = use_context::<Account>();
    let mut screen = use_context::<Screen>();
    let (key, done) = (id(&card), on(&card, "done"));
    let items = checklist(words(&card, "content"));
    rsx! {
        li {
            div { class: "tree-card",
                input { r#type: "checkbox", checked: done, aria_label: t("planning.tamamlandi"), oninput: { let card = card.clone(); move |_| account.tick("plans", &card, !done) } }
                button { class: if done { "link tree-open done" } else { "link tree-open" }, onclick: move |_| screen.editor.set(Some(Open::Card(key.clone()))), {words(&card, "title")} }
                Due { plan: card.clone() } Priority { card: card.clone() }
            }
            if !items.is_empty() { ul { class: "tree-tasks",
                for (i, (text, ticked)) in items.into_iter().enumerate() {
                    li { key: "{i}", label {
                        input { r#type: "checkbox", checked: ticked, oninput: {
                            let card = card.clone();
                            move |_| {
                                let mut card = card.clone();
                                let text = toggle_item(words(&card, "content"), i);
                                card.insert("content".into(), text.into());
                                account.put("plans", card);
                            }
                        } }
                        span { class: if ticked { "done" }, "{text}" }
                    } }
                }
            } }
        }
    }
}
#[component]
fn QuickCard(milestone: Doc, last: Option<f64>) -> Element {
    let account = use_context::<Account>();
    let mut title = use_signal(String::new);
    let add = move |()| {
        if title().trim().is_empty() {
            return;
        }
        let card = json!({
            "type": "card", "title": title().trim(), "board_id": words(&milestone, "board_id"), "milestone_id": words(&milestone, "id"),
            "content": "", "done": false, "due_at": null, "position": last, "priority": "normal", "remind": 0, "spent_min": 0,
        });
        if account.save(
            "plans",
            card.as_object().cloned().unwrap_or_default(),
            &place(&milestone),
        ) {
            title.set(String::new());
        }
    };
    rsx! { div { class: "quick-card", Line { value: title(), hint: t("planning.kart_ekle"), oninput: move |v| title.set(v), onenter: add } } }
}
