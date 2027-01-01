//! Parts the screens share.
use crate::{
    language,
    plan::dates::{self, add, add_months},
    session::Account,
};
use chrono::{Datelike, NaiveDate, NaiveTime};
use dioxus::{html::NamedKey, prelude::*};

/// Lucide's drawings (see THIRD-PARTY-NOTICES).
pub mod icon {
    pub const PLUS: &str = "M5 12h14M12 5v14";
    pub const CLOSE: &str = "M18 6 6 18M6 6l12 12";
    pub const BELL: &str = "M10.268 21a2 2 0 0 0 3.464 0M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326";
    pub const REPEAT: &str =
        "m17 2 4 4-4 4M3 11v-1a4 4 0 0 1 4-4h14M7 22l-4-4 4-4M21 13v1a4 4 0 0 1-4 4H3";
    pub const GIFT: &str = "M12 7v14M20 11v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8M7.5 7a1 1 0 0 1 0-5A4.8 8 0 0 1 12 7a4.8 8 0 0 1 4.5-5 1 1 0 0 1 0 5M4 7h16a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1z";
    pub const CALENDAR: &str = "M8 2v3M16 2v3M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18";
    pub const TODO: &str = "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM16 9l-5.5 5.5L8 12";
    pub const FLAG: &str = "M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2q2 0 3.067-.8A1 1 0 0 1 20 4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528";
    pub const FOLDER: &str = "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z";
    pub const BACK: &str = "m12 19-7-7 7-7M19 12H5";
    pub const EDIT: &str = "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM15 5l4 4";
    pub const PIN: &str = "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z";
    pub const KANBAN: &str = "M5 3v14M12 3v8M19 3v18";
    pub const TREE: &str = "M8 5h13M13 12h8M13 19h8M3 10a2 2 0 0 0 2 2h3M3 5v12a2 2 0 0 0 2 2h3";
    pub const TIMER: &str = "M10 2h4M12 14l3-3M4 14a8 8 0 1 0 16 0a8 8 0 1 0-16 0";
    pub const PLAY: &str =
        "M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z";
    pub const STOP: &str =
        "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z";
    pub const CART: &str = "M2.05 2.05l1.099-.028a1 1 0 0 1 1.008.815l2.69 14.347A1 1 0 0 0 7.83 18H18M4.563 5h16.435a1 1 0 0 1 .981 1.204l-1.026 6.226A2 2 0 0 1 18.962 14H6.25M16 20a2 2 0 1 0 4 0a2 2 0 1 0-4 0M6 20a2 2 0 1 0 4 0a2 2 0 1 0-4 0";
    pub const FRIDGE: &str =
        "M5 6a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2zM5 10h14M15 7v6";
    pub const WALLET: &str = "M19 7V4a1 1 0 0 0-1-1H5a2 2 0 0 0 0 4h15a1 1 0 0 1 1 1v4h-3a2 2 0 0 0 0 4h3a1 1 0 0 0 1-1v-2a1 1 0 0 0-1-1M3 5v14a2 2 0 0 0 2 2h15a1 1 0 0 0 1-1v-4";
    pub const HABIT: &str = "M8 2v3M16 2v3M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM3 9h18M9 15l2 2 4-4";
    pub const TRASH: &str = "M10 11v6M14 11v6M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2";
    pub const CHART: &str = "M21 12c.552 0 1.005-.449.95-.998a10 10 0 0 0-8.953-8.951c-.55-.055-.998.398-.998.95v8a1 1 0 0 0 1 1zM21.21 15.89A10 10 0 1 1 8 2.83";
    pub const COINS: &str = "M13.744 17.736a6 6 0 1 1-7.48-7.48M15 6h1v4M6.134 14.768l.866-.5 2 3.464M10 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0";
    pub const FLAME: &str = "M12 3q1 4 4 6.5t3 5.5a1 1 0 0 1-14 0 5 5 0 0 1 1-3 1 1 0 0 0 5 0c0-2-1.5-3-1.5-5q0-2 2.5-4";
    pub const USERS: &str = "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M16 3.128a4 4 0 0 1 0 7.744M22 21v-2a4 4 0 0 0-3-3.87M5 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0";
    pub const COMMENT: &str = "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z";
    pub const AT: &str =
        "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8";
    pub const HOURGLASS: &str = "M5 22h14M5 2h14M17 22v-4.172a2 2 0 0 0-.586-1.414L12 12l-4.414 4.414A2 2 0 0 0 7 17.828V22M7 2v4.172a2 2 0 0 0 .586 1.414L12 12l4.414-4.414A2 2 0 0 0 17 6.172V2";
    pub const CHECK: &str = "M20 6 9 17l-5-5";
    pub const HOUSE: &str = "M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
    pub const MINUS: &str = "M5 12h14";
}
#[component]
pub fn Icon(d: &'static str) -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round", "aria-hidden": "true",
            path { d }
        }
    }
}
/// A button that opens a list to choose from: the renderer has no `select` of its own yet.
#[component]
pub fn Choice(
    label: String,
    options: Vec<(String, String)>,
    value: String,
    onchoose: EventHandler<String>,
) -> Element {
    let mut open = use_signal(|| false);
    let name = options.iter().find(|o| o.0 == value).map_or("", |o| &o.1);
    rsx! {
        div { class: "choice menu",
            span { "{label}" }
            button { class: "btn", r#type: "button", aria_expanded: open(), onclick: move |_| open.toggle(), "{name}" }
            if open() {
                div { class: "menu-list",
                    for (key, name) in options.clone() {
                        button { key: "{key}", r#type: "button", class: if key == value { "on" }, lang: "{key}",
                            onclick: { let key = key.clone(); move |_| { open.set(false); onchoose(key.clone()); } },
                            "{name}"
                        }
                    }
                }
            }
        }
    }
}
/// Who sees a record: only me, or the members of a space. Not shown to someone without a space for such records.
#[component]
pub fn Who(coll: &'static str, value: Signal<Option<String>>) -> Element {
    let account = use_context::<Account>();
    let spaces = account
        .client()
        .spaces()
        .into_iter()
        .filter(|s| s.takes(coll));
    let spaces: Vec<_> = spaces.map(|s| (s.id, s.name)).collect();
    if spaces.is_empty() {
        return rsx! {};
    }
    let options: Vec<_> = std::iter::once((String::new(), language::t("sharing.yalnizca_ben")))
        .chain(spaces)
        .collect();
    rsx! {
        Choice { label: language::t("sharing.kimler_gorsun"), value: value().unwrap_or_default(), options,
            onchoose: move |s: String| value.set(Some(s).filter(|s| !s.is_empty())) }
    }
}
/// The space a record is in, if it is shared.
#[component]
pub fn Shared(space: Option<String>) -> Element {
    let account = use_context::<Account>();
    let name = space
        .and_then(|id| account.client().spaces().into_iter().find(|s| s.id == id))
        .map(|s| s.name);
    rsx! {
        if let Some(name) = name { span { class: "space-badge", title: language::with("sharing.ortak_alan", &name), Icon { d: icon::USERS } span { "{name}" } } }
    }
}
const COLORS: [(&str, &str); 11] = [
    ("default", "colors.varsayilan"),
    ("red", "colors.kirmizi"),
    ("orange", "colors.turuncu"),
    ("yellow", "colors.sari"),
    ("green", "colors.yesil"),
    ("teal", "colors.camgobegi"),
    ("blue", "colors.mavi"),
    ("purple", "colors.mor"),
    ("pink", "colors.pembe"),
    ("brown", "colors.kahverengi"),
    ("gray", "colors.gri"),
];
/// The class that gives a part its colour.
pub fn color_class(color: &str) -> String {
    let known = COLORS.iter().any(|c| c.0 == color && c.0 != "default");
    if known {
        format!("note-c-{color}")
    } else {
        String::new()
    }
}
#[component]
pub fn Swatches(value: Signal<String>) -> Element {
    rsx! {
        p { class: "opts-label", {language::t("colors.renk")} }
        div { class: "colors tints", role: "group",
            for (color, name) in COLORS {
                button { key: "{color}", r#type: "button", class: if value() == color { format!("{} on", color_class(color)) } else { color_class(color) },
                    title: language::t(name), aria_label: language::t(name), aria_pressed: value() == color, onclick: move |_| value.set(color.into()) }
            }
        }
    }
}
/// A sign for a record: typed, or one of these.
#[component]
pub fn Sign(value: Signal<String>, signs: Vec<&'static str>) -> Element {
    rsx! {
        div { class: "field", {language::t("habits.simge")}
            div { class: "habit-emoji-row",
                input { r#type: "text", class: "habit-emoji-input", aria_label: language::t("habits.simge"), value: "{value}", oninput: move |e| value.set(e.value().chars().take(8).collect()) }
                for sign in signs { button { key: "{sign}", r#type: "button", class: "habit-emoji-pick", onclick: move |_| value.set(sign.into()), "{sign}" } }
            }
        }
    }
}
/// A labelled line of a form.
#[component]
pub fn Field(
    label: String,
    value: Signal<String>,
    #[props(default)] hint: String,
    #[props(default)] bad: bool,
) -> Element {
    rsx! {
        label { class: if bad { "field bad" } else { "field" }, "{label}" Line { value: value(), hint, oninput: move |v| value.set(v) } }
    }
}
/// What is done with a form: delete, leave or save it.
#[component]
pub fn FormFoot(
    #[props(default)] bad: bool,
    onsave: EventHandler<()>,
    onclose: EventHandler<()>,
    #[props(default)] onremove: Option<EventHandler<()>>,
) -> Element {
    rsx! {
        div { class: "row foot",
            if let Some(remove) = onremove { button { class: "btn danger", r#type: "button", onclick: move |_| { remove(()); onclose(()) }, {language::t("notes.sil")} } }
            span { class: "spacer" }
            button { class: "btn", r#type: "button", onclick: move |_| onclose(()), {language::t("ai.vazgec")} }
            button { class: "btn primary", r#type: "button", disabled: bad, onclick: move |_| onsave(()), {language::t("ai.kaydet")} }
        }
    }
}
/// A screen with nothing on it yet.
#[component]
pub fn Empty(d: &'static str, text: String) -> Element {
    rsx! { div { class: "empty", Icon { d } p { "{text}" } } }
}
/// Something over the screen that has to be dealt with first.
#[component]
pub fn Sheet(title: String, onclose: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div { class: "sheet-back", onclick: move |_| onclose(()),
            div { class: "sheet", role: "dialog", aria_label: "{title}", onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| if e.key() == Key::Named(NamedKey::Escape) { onclose(()) },
                header {
                    h2 { "{title}" }
                    button { class: "icon-btn", r#type: "button", aria_label: language::t("create.kapat"), onclick: move |_| onclose(()), Icon { d: icon::CLOSE } }
                }
                {children}
            }
        }
    }
}
/// One line to write in. The renderer draws no `placeholder` of its own yet, so it is drawn over the empty line.
#[component]
pub fn Line(
    value: String,
    hint: String,
    oninput: EventHandler<String>,
    #[props(default)] onenter: EventHandler<()>,
) -> Element {
    let empty = value.is_empty() && cfg!(not(target_arch = "wasm32"));
    rsx! {
        div { class: "line",
            input {
                r#type: "text", value: "{value}", placeholder: "{hint}", aria_label: "{hint}", oninput: move |e| oninput(e.value()),
                onkeydown: move |e| if e.key() == Key::Named(NamedKey::Enter) { e.prevent_default(); onenter(()) },
            }
            if empty { span { class: "ghost", "aria-hidden": "true", "{hint}" } }
        }
    }
}
/// A question before something that cannot be taken back easily.
#[component]
pub fn Ask(text: String, yes: String, onanswer: EventHandler<bool>) -> Element {
    rsx! {
        div { class: "sheet-back", onclick: move |_| onanswer(false),
            div { class: "sheet ask", role: "alertdialog", aria_label: "{text}", onclick: move |e| e.stop_propagation(),
                p { "{text}" }
                div { class: "row foot",
                    span { class: "spacer" }
                    button { class: "btn", r#type: "button", onclick: move |_| onanswer(false), {language::t("ai.vazgec")} }
                    button { class: "btn danger", r#type: "button", onclick: move |_| onanswer(true), "{yes}" }
                }
            }
        }
    }
}
/// What is being dragged, if anything. Done with plain mouse events: the renderer has no dragging of its own.
#[derive(Clone, Copy)]
pub struct Held {
    id: Signal<Option<String>>,
    /// What lies under it.
    over: Signal<String>,
    /// It was just put down. The renderer takes that for a click on what lies there, a browser does not.
    dropped: Signal<bool>,
}
impl Held {
    pub fn new() -> Self {
        Self {
            id: Signal::new(None),
            over: Signal::new(String::new()),
            dropped: Signal::new(false),
        }
    }
    pub fn take_up(mut self, e: &MouseEvent, id: &str) {
        // Otherwise what lies around it lets go of everything.
        e.stop_propagation();
        self.dropped.set(false);
        self.id.set(Some(id.into()));
        self.over.set(String::new());
    }
    /// The pointer is over a place where it can be put.
    pub fn pass(mut self, place: &str) {
        if self.id.peek().is_some() && *self.over.peek() != place {
            self.over.set(place.into());
        }
    }
    /// What is put here; nothing when it never left its own place.
    pub fn put(mut self, place: &str) -> Option<String> {
        let moved = *self.over.peek() == place;
        let held = self.id.take().filter(|_| moved);
        self.dropped.set(held.is_some());
        held
    }
    /// The button went down beside everything that can be moved.
    pub fn press(mut self) {
        self.dropped.set(false);
        self.let_go();
    }
    /// A click that is meant as one.
    pub fn is_click(self) -> bool {
        !*self.dropped.peek()
    }
    pub fn let_go(mut self) {
        if self.id.peek().is_some() {
            self.id.set(None);
        }
    }
    pub fn holds(self, id: &str) -> bool {
        self.id.read().as_deref() == Some(id) && !self.over.read().is_empty()
    }
    pub fn is_over(self, place: &str) -> bool {
        self.id.read().is_some() && *self.over.read() == place
    }
}
/// Picks a day from a small month.
#[component]
pub fn DayField(
    label: String,
    value: Option<NaiveDate>,
    onchoose: EventHandler<Option<NaiveDate>>,
) -> Element {
    let mut shown = use_signal(|| None::<NaiveDate>);
    let text = value.map_or_else(|| language::t("tasks.tarihsiz"), language::plain_day);
    let start = value.unwrap_or_else(dates::today);
    rsx! {
        div { class: "choice menu",
            span { "{label}" }
            button { class: "btn", r#type: "button", aria_expanded: shown().is_some(),
                onclick: move |_| { let now = shown(); shown.set(if now.is_some() { None } else { Some(start) }) }, Icon { d: icon::CALENDAR } "{text}"
            }
            if let Some(month) = shown() {
                div { class: "menu-list days",
                    div { class: "row between",
                        button { class: "icon-btn", r#type: "button", aria_label: language::t("calendar.onceki"), onclick: move |_| shown.set(Some(add_months(month, -1, 1))), "‹" }
                        b { {language::month_name(month)} }
                        input { r#type: "text", class: "year", aria_label: language::month(month), value: "{month.year()}",
                            oninput: move |e| if let Some(day) = e.value().trim().parse().ok().filter(|y| (1900..2200).contains(y)).and_then(|y| NaiveDate::from_ymd_opt(y, month.month(), 1)) { shown.set(Some(day)) } }
                        button { class: "icon-btn", r#type: "button", aria_label: language::t("calendar.sonraki"), onclick: move |_| shown.set(Some(add_months(month, 1, 1))), "›" }
                    }
                    div { class: "day-grid",
                        for n in 0..7 { span { {language::weekday(add(dates::start_of_week(month, language::week_start()), n))} } }
                        for d in dates::month_grid(month, language::week_start()) {
                            button { key: "{d}", r#type: "button",
                                class: if Some(d) == value { "on" } else if d == dates::today() { "today" } else if d.month() != month.month() { "out" },
                                onclick: move |_| { shown.set(None); onchoose(Some(d)); },
                                "{d.day()}"
                            }
                        }
                    }
                    button { class: "link", r#type: "button", onclick: move |_| { shown.set(None); onchoose(None); }, {language::t("tasks.tarihsiz")} }
                }
            }
        }
    }
}
/// "1,5" or "1.5"; None for what is no number. Nothing written is nothing: `Some(None)`.
pub fn read_number(text: &str) -> Option<Option<f64>> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Some(None);
    }
    text.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n >= 0.)
        .map(Some)
}
/// "9", "9:30", "0930" or "9.30"
pub fn read_time(text: &str) -> Option<NaiveTime> {
    let text = text.trim();
    let (hour, minute) = match text.split_once([':', '.']) {
        Some(parts) => parts,
        None if text.len() > 2 => text.split_at_checked(text.len() - 2)?,
        None => (text, "0"),
    };
    NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn times() {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0);
        assert_eq!(
            ["9", "9:30", " 0930 ", "21.05"].map(read_time),
            [at(9, 0), at(9, 30), at(9, 30), at(21, 5)]
        );
        assert_eq!(["", "25", "9:61", "şimdi", "é30"].map(read_time), [None; 5]);
    }
}
