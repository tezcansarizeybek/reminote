//! An Excel file as cells: shows them, works its formulas out again after a change, and writes only what changed back
//! into the original file (web/src/file-sheet-model.ts). The formulas are worked out by IronCalc; one that it does not
//! get the same result for as the file has is left for Excel, which does all of them when it opens the file.
use crate::{
    house::money,
    office::{Parts, attribute, repack, unpack},
};
use chrono::{Duration, NaiveDate};
use ironcalc_base::{Model, cell::CellValue, types::CellType};
use quick_xml::{
    Reader,
    escape::{escape, unescape},
    events::{BytesStart, Event},
};
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

/// Row and column, from 0.
pub type Place = (usize, usize);
const MOST: usize = 400_000;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Nothing,
    Number(f64),
    Text(String),
    Truth(bool),
    Error(String),
}
impl Value {
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => {
                (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.)
            }
            (Self::Nothing, Self::Text(t)) | (Self::Text(t), Self::Nothing) => t.is_empty(),
            _ => self == other,
        }
    }
}
#[derive(Clone, Debug)]
struct Cell {
    value: Value,
    formula: Option<String>,
    look: usize,
    /// Part of an array, a data table or the heading of a table: changing it alone would break the file.
    fixed: bool,
    /// Excel has to say what it is now.
    open: bool,
    /// Where it is in the file, and whether its formula is written once for many.
    at: Option<Range<usize>>,
    shared: bool,
}
struct Row {
    tag: Range<usize>,
    /// Where `</row>` begins; None for an empty one.
    end: Option<usize>,
}
pub struct Sheet {
    pub name: String,
    path: String,
    cells: BTreeMap<Place, Cell>,
    rows: BTreeMap<usize, Row>,
    data: Row,
    pub height: usize,
    pub width: usize,
}
pub struct Workbook {
    bytes: Vec<u8>,
    parts: Parts,
    pub sheets: Vec<Sheet>,
    looks: Vec<Shown>,
    from_1904: bool,
    names: Vec<(String, Option<u32>, String)>,
    engine: Option<Engine>,
    edited: BTreeMap<(usize, Place), ()>,
}
struct Engine {
    model: Model<'static>,
    /// The formulas it gets the file's own results for.
    trusted: Vec<(usize, Place)>,
    others: Vec<(usize, Place)>,
}
/// What a walk through a part comes by, and where that is.
enum Step<'a> {
    Open(&'a BytesStart<'a>, Range<usize>, bool),
    /// With the text right before it
    Close(&'a str, &'a str, Range<usize>),
}
fn walk(xml: &str, mut each: impl FnMut(Step)) -> Option<()> {
    let mut reader = Reader::from_str(xml);
    let mut from = 0;
    loop {
        let before = reader.buffer_position() as usize;
        let event = reader.read_event().ok()?;
        let at = before..reader.buffer_position() as usize;
        match event {
            Event::Start(e) => {
                from = at.end;
                each(Step::Open(&e, at, false));
            }
            Event::Empty(e) => {
                each(Step::Open(&e, at.clone(), true));
                each(Step::Close(e.local_name().as_ref(), "", at));
            }
            Event::End(e) => {
                let text = xml.get(from..before).unwrap_or_default();
                from = at.end;
                each(Step::Close(e.local_name().as_ref(), text, at));
            }
            Event::Eof => return Some(()),
            _ => {}
        }
    }
}
fn said(text: &str) -> String {
    unescape(text).map(|t| t.into_owned()).unwrap_or_default()
}
fn is_on(e: &BytesStart, name: &str) -> bool {
    matches!(attribute(e, name).as_deref(), Some("1" | "true"))
}
/// "C7" is column 2, row 6.
fn place(name: &str) -> Option<(usize, usize)> {
    let letters = name.bytes().take_while(u8::is_ascii_alphabetic).count();
    let column = name[..letters].bytes().try_fold(0usize, |n, b| {
        n.checked_mul(26)?
            .checked_add((b.to_ascii_uppercase() - b'A') as usize + 1)
    })?;
    Some((
        name[letters..].parse::<usize>().ok()?.checked_sub(1)?,
        column.checked_sub(1)?,
    ))
}
/// "A1:C7"
fn area(text: &str) -> Option<(Place, Place)> {
    let (from, to) = text.split_once(':').unwrap_or((text, text));
    Some((place(from)?, place(to)?))
}
pub fn letters(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return out;
        }
        n = n / 26 - 1;
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Plain,
    Day,
    Time,
    Percent,
}
fn shown(id: usize, code: Option<&String>) -> Shown {
    match (id, code) {
        (14..=17 | 22, None) => Shown::Day,
        (18..=21 | 45..=47, None) => Shown::Time,
        (9 | 10, None) => Shown::Percent,
        (_, Some(code)) => {
            // Words in quotes and colours in brackets are no pattern.
            let mut quiet = None;
            let code: String = code
                .to_lowercase()
                .chars()
                .filter(|c| match (quiet, c) {
                    (Some(end), c) => {
                        if *c == end {
                            quiet = None
                        }
                        false
                    }
                    (None, '"') => {
                        quiet = Some('"');
                        false
                    }
                    (None, '[') => {
                        quiet = Some(']');
                        false
                    }
                    _ => true,
                })
                .collect();
            if code.contains('y') || code.contains('d') {
                Shown::Day
            } else if code.contains('h') {
                Shown::Time
            } else if code.contains('%') {
                Shown::Percent
            } else {
                Shown::Plain
            }
        }
        _ => Shown::Plain,
    }
}
fn first_day(from_1904: bool) -> NaiveDate {
    let day = if from_1904 {
        (1904, 1, 1)
    } else {
        (1899, 12, 30)
    };
    NaiveDate::from_ymd_opt(day.0, day.1, day.2).unwrap_or_default()
}
fn number(n: f64, how: Shown, from_1904: bool) -> String {
    let seconds = (n.fract() * 86_400.).round() as i64;
    let clock = || format!("{:02}:{:02}", seconds / 3600, seconds / 60 % 60);
    match how {
        Shown::Day if (0. ..2_958_466.).contains(&n) => {
            let day = (first_day(from_1904) + Duration::days(n as i64))
                .format("%Y-%m-%d")
                .to_string();
            if seconds > 0 {
                format!("{day} {}", clock())
            } else {
                day
            }
        }
        Shown::Time if (0. ..1.).contains(&n) => clock(),
        Shown::Percent => format!("{}%", tidy(n * 100.)),
        _ => tidy(n),
    }
}
/// 0.1 + 0.2 is stored as 0.30000000000000004.
fn tidy(n: f64) -> String {
    let text = format!("{n:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}
/// Relations of a part: id, kind and target.
fn relations(parts: &Parts, path: &str) -> Vec<(String, String, String)> {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut all = vec![];
    if let Some(xml) = parts.get(&format!("{dir}/_rels/{name}.rels")) {
        walk(xml, |s| {
            if let Step::Open(e, ..) = s
                && let (Some(id), Some(kind), Some(to)) = (
                    attribute(e, "Id"),
                    attribute(e, "Type"),
                    attribute(e, "Target"),
                )
            {
                let kind = kind.rsplit('/').next().unwrap_or_default().to_owned();
                all.push((id, kind, resolve(dir, &to)));
            }
        });
    }
    all
}
fn resolve(dir: &str, to: &str) -> String {
    if let Some(whole) = to.strip_prefix('/') {
        return whole.into();
    }
    let mut path: Vec<&str> = dir.split('/').collect();
    for step in to.split('/') {
        match step {
            ".." => drop(path.pop()),
            "." => {}
            _ => path.push(step),
        }
    }
    path.join("/")
}
/// A sheet's part where every row and cell says its place: some programs leave that out where it follows.
fn with_places(xml: &str) -> Option<String> {
    let (mut row, mut column, mut missing) = (0, 0, vec![]);
    walk(xml, |s| {
        let Step::Open(e, at, _) = s else { return };
        let mut place = |now: String| missing.push((at.start + 1 + e.name().as_ref().len(), now));
        match e.local_name().as_ref() {
            "row" => {
                match attribute(e, "r").and_then(|r| r.parse::<usize>().ok()) {
                    Some(r) => row = r,
                    None => {
                        row += 1;
                        place(format!(" r=\"{row}\""));
                    }
                }
                column = 0;
            }
            "c" => match attribute(e, "r").and_then(|r| self::place(&r)) {
                Some(p) => column = p.1 + 1,
                None => {
                    place(format!(" r=\"{}{row}\"", letters(column)));
                    column += 1;
                }
            },
            _ => {}
        }
    })?;
    let mut xml = xml.to_owned();
    for (at, text) in missing.into_iter().rev() {
        xml.insert_str(at, &text);
    }
    Some(xml)
}
/// Formulas written once for many cells: where, and the number they go by.
type Shared = Vec<(Place, String)>;
fn read_sheet(
    name: String,
    path: String,
    xml: &str,
    strings: &[String],
) -> Option<(Sheet, Shared)> {
    let mut sheet = Sheet {
        name,
        path,
        cells: BTreeMap::new(),
        rows: BTreeMap::new(),
        data: Row {
            tag: 0..0,
            end: None,
        },
        height: 0,
        width: 0,
    };
    let (mut shared, mut arrays): (Shared, Vec<(Place, Place)>) = (vec![], vec![]);
    let mut now = None::<(Place, Cell, String)>;
    let (mut row, mut inline, mut sound) = (0, String::new(), false);
    walk(xml, |s| match s {
        Step::Open(e, at, empty) => match e.local_name().as_ref() {
            "sheetData" => sheet.data.tag = at,
            "row" => {
                row = attribute(e, "r").and_then(|r| r.parse().ok()).unwrap_or(1) - 1;
                sheet.rows.insert(row, Row { tag: at, end: None });
            }
            "c" => {
                let look = attribute(e, "s").and_then(|s| s.parse().ok()).unwrap_or(0);
                let cell = Cell {
                    value: Value::Nothing,
                    formula: None,
                    look,
                    fixed: false,
                    open: false,
                    at: Some(at),
                    shared: false,
                };
                now = attribute(e, "r")
                    .and_then(|r| place(&r))
                    .map(|p| (p, cell, attribute(e, "t").unwrap_or_default()));
                inline.clear();
            }
            "rPh" => sound = !empty,
            "f" => {
                if let Some((p, cell, _)) = &mut now {
                    cell.formula = Some(String::new());
                    match attribute(e, "t").as_deref() {
                        Some("shared") => {
                            cell.shared = true;
                            shared.push((*p, attribute(e, "si").unwrap_or_default()));
                        }
                        Some("array" | "dataTable") => {
                            cell.fixed = true;
                            arrays.extend(attribute(e, "ref").and_then(|r| area(&r)));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        },
        Step::Close("sheetData", _, at) if at != sheet.data.tag => sheet.data.end = Some(at.start),
        Step::Close("row", _, at) => {
            if let Some(r) = sheet.rows.get_mut(&row)
                && at != r.tag
            {
                r.end = Some(at.start);
            }
        }
        Step::Close("rPh", ..) => sound = false,
        Step::Close("f", text, _) => {
            if let Some((_, cell, _)) = &mut now {
                cell.formula = Some(said(text))
            }
        }
        Step::Close("t", text, _) if !sound => inline.push_str(&said(text)),
        Step::Close("v", text, _) => {
            if let Some((_, cell, kind)) = &mut now {
                cell.value = match kind.as_str() {
                    "s" => Value::Text(
                        text.trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| strings.get(i).cloned())
                            .unwrap_or_default(),
                    ),
                    "b" => Value::Truth(text.trim() == "1"),
                    "e" => Value::Error(said(text)),
                    "str" => Value::Text(said(text)),
                    _ => text.trim().parse().map_or(Value::Nothing, Value::Number),
                };
            }
        }
        Step::Close("c", _, at) => {
            if let Some((p, mut cell, kind)) = now.take() {
                if kind == "inlineStr" {
                    cell.value = Value::Text(std::mem::take(&mut inline));
                }
                cell.at = cell.at.map(|a| a.start..at.end);
                if cell.value != Value::Nothing || cell.formula.is_some() {
                    sheet.height = sheet.height.max(p.0 + 1);
                    sheet.width = sheet.width.max(p.1 + 1);
                }
                sheet.cells.insert(p, cell);
            }
        }
        _ => {}
    })?;
    sheet.fix(&arrays);
    Some((sheet, shared))
}
impl Sheet {
    fn fix(&mut self, areas: &[(Place, Place)]) {
        for (p, cell) in &mut self.cells {
            cell.fixed |= areas
                .iter()
                .any(|(a, b)| (a.0..=b.0).contains(&p.0) && (a.1..=b.1).contains(&p.1));
        }
    }
}
impl Workbook {
    pub fn open(bytes: &[u8]) -> Option<Self> {
        let mut parts = unpack(bytes, |n| {
            (n.starts_with("xl/") || n == "[Content_Types].xml")
                && (n.ends_with(".xml") || n.ends_with(".rels"))
        })?;
        let book = parts.get("xl/workbook.xml")?.clone();
        let targets = relations(&parts, "xl/workbook.xml");
        let (mut found, mut from_1904, mut names, mut scope) = (vec![], false, vec![], None);
        walk(&book, |s| match s {
            Step::Open(e, ..) => match e.local_name().as_ref() {
                // "id" is the relation; "sheetId" is something else.
                "sheet" => found.extend(attribute(e, "name").zip(attribute(e, "id"))),
                "workbookPr" => from_1904 = is_on(e, "date1904"),
                "definedName" => {
                    scope = attribute(e, "name")
                        .map(|n| (n, attribute(e, "localSheetId").and_then(|i| i.parse().ok())))
                }
                _ => {}
            },
            Step::Close("definedName", text, _) => {
                if let Some((name, sheet)) = scope.take() {
                    names.push((name, sheet, said(text)))
                }
            }
            _ => {}
        })?;
        let mut strings: Vec<String> = vec![];
        // The reading of a word in small letters above it is not part of it.
        let mut sound = false;
        if let Some(xml) = parts.get("xl/sharedStrings.xml") {
            walk(xml, |s| match s {
                Step::Open(e, _, empty) => match e.local_name().as_ref() {
                    "si" => strings.push(String::new()),
                    "rPh" => sound = !empty,
                    _ => {}
                },
                Step::Close("rPh", ..) => sound = false,
                Step::Close("t", text, _) if !sound => {
                    if let Some(last) = strings.last_mut() {
                        last.push_str(&said(text))
                    }
                }
                _ => {}
            })?;
        }
        let (mut codes, mut looks, mut cells) = (HashMap::new(), vec![], false);
        if let Some(xml) = parts.get("xl/styles.xml") {
            walk(xml, |s| match s {
                Step::Open(e, ..) => {
                    let id = |e| attribute(e, "numFmtId").and_then(|n| n.parse::<usize>().ok());
                    match e.local_name().as_ref() {
                        "numFmt" => {
                            if let (Some(id), Some(code)) = (id(e), attribute(e, "formatCode")) {
                                codes.insert(id, code);
                            }
                        }
                        "cellXfs" => cells = true,
                        "xf" if cells => looks.push(id(e).unwrap_or(0)),
                        _ => {}
                    }
                }
                Step::Close("cellXfs", ..) => cells = false,
                _ => {}
            })?;
        }
        let looks = looks
            .into_iter()
            .map(|id| shown(id, codes.get(&id)))
            .collect();
        let (mut sheets, mut groups, mut total) = (vec![], vec![], 0);
        for (name, id) in found {
            // Charts can be sheets of their own.
            let Some((_, _, path)) = targets.iter().find(|t| t.0 == id && t.1 == "worksheet")
            else {
                continue;
            };
            let xml = with_places(parts.get(path)?)?;
            let (mut sheet, shared) = read_sheet(name, path.clone(), &xml, &strings)?;
            parts.insert(path.clone(), xml);
            total += sheet.cells.len();
            if total > MOST {
                return None;
            }
            // The headings of a table are repeated in a part of its own.
            let mut headings = vec![];
            for (_, _, path) in relations(&parts, path).iter().filter(|r| r.1 == "table") {
                walk(parts.get(path)?, |s| {
                    if let Step::Open(e, ..) = s
                        && e.local_name().as_ref() == "table"
                        && let Some((a, b)) = attribute(e, "ref").and_then(|r| area(&r))
                    {
                        if attribute(e, "headerRowCount").as_deref() != Some("0") {
                            headings.push((a, (a.0, b.1)));
                        }
                        if attribute(e, "totalsRowCount").is_some_and(|n| n != "0") {
                            headings.push(((b.0, a.1), b));
                        }
                    }
                })?;
            }
            sheet.fix(&headings);
            groups.push(shared);
            sheets.push(sheet);
        }
        let mut book = Self {
            bytes: bytes.to_vec(),
            parts,
            sheets,
            looks,
            from_1904,
            names,
            engine: None,
            edited: BTreeMap::new(),
        };
        book.spell_out(groups);
        (!book.sheets.is_empty()).then_some(book)
    }
    /// Gives every cell of a shared formula its own text.
    fn spell_out(&mut self, groups: Vec<Shared>) {
        let Ok(mut model) = Model::new_empty("shared", "en", "UTC", "en") else {
            return;
        };
        for (sheet, shared) in self.sheets.iter_mut().zip(groups) {
            let mut first: HashMap<String, Place> = HashMap::new();
            for (p, group) in shared {
                let own = sheet.cells[&p].formula.clone().unwrap_or_default();
                if !own.is_empty() {
                    // Sheets it speaks of are not needed for moving it.
                    let _ = model.update_cell_with_formula(
                        0,
                        p.0 as i32 + 1,
                        p.1 as i32 + 1,
                        format!("={own}"),
                    );
                    first.insert(group, p);
                    continue;
                }
                let moved = first.get(&group).and_then(|f| {
                    model
                        .extend_to(
                            0,
                            f.0 as i32 + 1,
                            f.1 as i32 + 1,
                            p.0 as i32 + 1,
                            p.1 as i32 + 1,
                        )
                        .ok()
                });
                if let Some(cell) = sheet.cells.get_mut(&p) {
                    cell.formula = moved.and_then(|m| m.strip_prefix('=').map(str::to_owned));
                    cell.fixed |= cell.formula.is_none();
                }
            }
        }
    }
    fn cell(&self, sheet: usize, at: Place) -> Option<&Cell> {
        self.sheets.get(sheet)?.cells.get(&at)
    }
    /// The cell as it is shown, and whether that may no longer be right.
    pub fn shown(&self, sheet: usize, at: Place) -> (String, bool) {
        let Some(c) = self.cell(sheet, at) else {
            return Default::default();
        };
        let look = self.looks.get(c.look).copied().unwrap_or(Shown::Plain);
        let text = match &c.value {
            Value::Nothing => String::new(),
            Value::Number(n) => number(*n, look, self.from_1904),
            Value::Text(t) | Value::Error(t) => t.clone(),
            Value::Truth(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        };
        (text, c.open)
    }
    pub fn is_number(&self, sheet: usize, at: Place) -> bool {
        self.cell(sheet, at)
            .is_some_and(|c| matches!(c.value, Value::Number(_)))
    }
    pub fn is_fixed(&self, sheet: usize, at: Place) -> bool {
        self.cell(sheet, at).is_some_and(|c| c.fixed)
    }
    pub fn is_changed(&self) -> bool {
        !self.edited.is_empty()
    }
    /// What is written in the cell.
    pub fn content(&self, sheet: usize, at: Place) -> String {
        match self.cell(sheet, at) {
            Some(Cell {
                formula: Some(f), ..
            }) => format!("={f}"),
            _ => self.shown(sheet, at).0,
        }
    }
    /// Writes into a cell what was typed: a formula after "=", a number, a day, or text.
    pub fn set(&mut self, sheet: usize, at: Place, typed: &str) {
        if typed == self.content(sheet, at) || self.is_fixed(sheet, at) {
            return;
        }
        if self.engine.is_none() {
            self.engine = self.start();
        }
        let look = self.cell(sheet, at).map_or(0, |c| c.look);
        let how = self.looks.get(look).copied().unwrap_or(Shown::Plain);
        let formula = typed
            .trim()
            .strip_prefix('=')
            .map(|f| separated(f.trim()))
            .filter(|f| !f.is_empty());
        let value = if formula.is_some() {
            Value::Nothing
        } else {
            self.read(typed, how)
        };
        let Some(s) = self.sheets.get_mut(sheet) else {
            return;
        };
        let old = s.cells.get(&at);
        let cell = Cell {
            value,
            look,
            fixed: false,
            open: formula.is_some(),
            formula,
            at: old.and_then(|c| c.at.clone()),
            shared: old.is_some_and(|c| c.shared),
        };
        (s.height, s.width) = (s.height.max(at.0 + 1), s.width.max(at.1 + 1));
        if let Some(e) = &mut self.engine {
            e.put(sheet, at, &cell);
            e.others.retain(|o| *o != (sheet, at));
            e.trusted.retain(|o| *o != (sheet, at));
            if cell.formula.is_some() {
                e.trusted.push((sheet, at));
            }
        }
        s.cells.insert(at, cell);
        self.edited.insert((sheet, at), ());
        self.work_out();
    }
    fn read(&self, typed: &str, how: Shown) -> Value {
        let text = typed.trim();
        if let Some(text) = text.strip_prefix('\'') {
            return Value::Text(text.into());
        }
        if text.is_empty() {
            return Value::Nothing;
        }
        if let Some(day) = ["%Y-%m-%d", "%d.%m.%Y", "%d/%m/%Y"]
            .iter()
            .find_map(|f| NaiveDate::parse_from_str(text, f).ok())
            && how == Shown::Day
        {
            return Value::Number((day - self.first_day()).num_days() as f64);
        }
        let (bare, share) = text
            .strip_suffix('%')
            .map_or((text, 1.), |t| (t.trim(), 0.01));
        let is_number = bare
            .chars()
            .all(|c| c.is_ascii_digit() || ".,-+".contains(c))
            && bare.bytes().any(|b| b.is_ascii_digit());
        // A telephone number begins with a zero that counts.
        let is_code = bare.len() > 1 && bare.starts_with('0') && !bare[1..].starts_with(['.', ',']);
        match money::read(bare.trim_start_matches(['-', '+'])).filter(|_| is_number && !is_code) {
            Some(n) => Value::Number(if bare.starts_with('-') { -n } else { n } * share),
            None => match text.to_uppercase().as_str() {
                "TRUE" | "DOĞRU" => Value::Truth(true),
                "FALSE" | "YANLIŞ" => Value::Truth(false),
                _ => Value::Text(typed.into()),
            },
        }
    }
    fn first_day(&self) -> NaiveDate {
        first_day(self.from_1904)
    }
    fn start(&self) -> Option<Engine> {
        let mut model = Model::new_empty("book", "en", "UTC", "en").ok()?;
        for (i, s) in self.sheets.iter().enumerate() {
            if i == 0 {
                model.rename_sheet_by_index(0, &s.name)
            } else {
                model.add_sheet(&s.name)
            }
            .ok()?;
        }
        if self.from_1904 {
            model.set_date_system(ironcalc_base::types::DateSystem::Excel1904);
        }
        for (name, scope, formula) in &self.names {
            let entry = ironcalc_base::DefinedNameEntry {
                name: name.clone(),
                scope: *scope,
                formula: formula.clone(),
                hidden: false,
                comment: String::new(),
            };
            let _ = model.new_defined_name(entry);
        }
        let mut engine = Engine {
            model,
            trusted: vec![],
            others: vec![],
        };
        let cells = || {
            self.sheets
                .iter()
                .enumerate()
                .flat_map(|(i, s)| s.cells.iter().map(move |(p, c)| (i, *p, c)))
        };
        for (i, p, c) in cells() {
            engine.put(i, p, c);
        }
        engine.model.evaluate();
        for (i, p, c) in cells().filter(|(_, _, c)| c.formula.is_some() && !c.fixed) {
            let now = engine.value(i, p);
            let same =
                c.value.is(&now) || (c.value == Value::Nothing && !matches!(now, Value::Error(_)));
            if same {
                engine.trusted.push((i, p))
            } else {
                engine.others.push((i, p))
            }
        }
        Some(engine)
    }
    fn work_out(&mut self) {
        let Some(e) = &mut self.engine else {
            for c in self.sheets.iter_mut().flat_map(|s| s.cells.values_mut()) {
                c.open |= c.formula.is_some();
            }
            return;
        };
        e.model.evaluate();
        for (i, p) in &e.trusted {
            if let Some(c) = self.sheets[*i].cells.get_mut(p) {
                (c.value, c.open) = (e.value(*i, *p), false);
            }
        }
        for (i, p) in &e.others {
            if let Some(c) = self.sheets[*i].cells.get_mut(p) {
                c.open = true;
            }
        }
    }
    /// The file with the changes.
    pub fn save(&self) -> Option<Vec<u8>> {
        let original = Self::open(&self.bytes)?;
        let mut new: BTreeMap<String, Option<String>> = BTreeMap::new();
        for (i, (sheet, was)) in self.sheets.iter().zip(&original.sheets).enumerate() {
            let breaks = sheet
                .cells
                .iter()
                .any(|(p, c)| c.shared && self.edited.contains_key(&(i, *p)));
            let changed: BTreeMap<Place, &Cell> = sheet
                .cells
                .iter()
                .filter(|(p, c)| {
                    self.edited.contains_key(&(i, **p))
                        || c.formula.is_some()
                            && (c.open
                                || breaks && c.shared
                                || was.cells.get(p).is_none_or(|w| !w.value.is(&c.value)))
                })
                .map(|(p, c)| (*p, c))
                .collect();
            if !changed.is_empty() {
                new.insert(
                    sheet.path.clone(),
                    Some(sheet.write(self.parts.get(&sheet.path)?, &changed)?),
                );
            }
        }
        if new.is_empty() {
            return Some(self.bytes.clone());
        }
        new.insert(
            "xl/workbook.xml".into(),
            Some(all_anew(self.parts.get("xl/workbook.xml")?)?),
        );
        // Excel's list of formulas: it makes a new one.
        for (_, _, chain) in relations(&self.parts, "xl/workbook.xml")
            .iter()
            .filter(|r| r.1 == "calcChain")
        {
            new.insert(chain.clone(), None);
            for (part, tag, name) in [
                ("xl/_rels/workbook.xml.rels", "Relationship", "Target"),
                ("[Content_Types].xml", "Override", "PartName"),
            ] {
                let mut xml = self.parts.get(part)?.clone();
                let mut gone = None;
                walk(&xml, |s| {
                    if let Step::Open(e, at, true) = s
                        && e.local_name().as_ref() == tag
                        && attribute(e, name).is_some_and(|t| t.ends_with("calcChain.xml"))
                    {
                        gone = Some(at);
                    }
                })?;
                if let Some(at) = gone {
                    xml.replace_range(at, "");
                    new.insert(part.into(), Some(xml));
                }
            }
        }
        repack(&self.bytes, new)
    }
}
impl Engine {
    fn put(&mut self, sheet: usize, at: Place, cell: &Cell) {
        let (s, r, c) = (sheet as u32, at.0 as i32 + 1, at.1 as i32 + 1);
        // One that does not go in is told apart by its result afterwards.
        let _ = match (&cell.formula, &cell.value) {
            (Some(f), _) if !cell.fixed => self.model.update_cell_with_formula(
                s,
                r,
                c,
                format!("={}", f.replace("_xlfn.", "").replace("_xlws.", "")),
            ),
            (_, Value::Nothing) => self.model.set_user_input(s, r, c, String::new()),
            (_, Value::Number(n)) => self.model.update_cell_with_number(s, r, c, *n),
            (_, Value::Truth(b)) => self.model.update_cell_with_bool(s, r, c, *b),
            (_, Value::Text(t) | Value::Error(t)) => self.model.update_cell_with_text(s, r, c, t),
        };
    }
    fn value(&self, sheet: usize, at: Place) -> Value {
        let (s, r, c) = (sheet as u32, at.0 as i32 + 1, at.1 as i32 + 1);
        let is_error = matches!(self.model.get_cell_type(s, r, c), Ok(CellType::ErrorValue));
        match self.model.get_cell_value_by_index(s, r, c) {
            Ok(CellValue::Number(n)) => Value::Number(n),
            Ok(CellValue::Boolean(b)) => Value::Truth(b),
            Ok(CellValue::String(t)) if is_error => Value::Error(t),
            Ok(CellValue::String(t)) => Value::Text(t),
            _ => Value::Nothing,
        }
    }
}
/// Excel keeps commas between the parts of a formula; in Turkish and many other languages one types semicolons.
fn separated(formula: &str) -> String {
    let mut quoted = None;
    formula
        .chars()
        .map(|c| {
            match quoted {
                Some(q) if q == c => quoted = None,
                None if matches!(c, '"' | '\'') => quoted = Some(c),
                _ => {}
            }
            if c == ';' && quoted.is_none() { ',' } else { c }
        })
        .collect()
}
/// Has Excel work everything out again when it opens the file.
fn all_anew(book: &str) -> Option<String> {
    let (mut known, mut after, mut prefix) = (None, 0, String::new());
    walk(book, |s| match s {
        Step::Open(e, at, _) if e.local_name().as_ref() == "calcPr" => {
            known = Some((at, e.name().as_ref().len(), is_on(e, "fullCalcOnLoad")))
        }
        Step::Open(e, ..) if e.local_name().as_ref() == "sheets" => {
            prefix = e.name().as_ref().trim_end_matches("sheets").to_owned()
        }
        // It comes right after these.
        Step::Close("sheets" | "functionGroups" | "externalReferences" | "definedNames", _, at) => {
            after = at.end
        }
        _ => {}
    })?;
    let mut book = book.to_owned();
    match known {
        Some((_, _, true)) => {}
        Some((at, name, false)) => book.insert_str(at.start + 1 + name, " fullCalcOnLoad=\"1\""),
        None => book.insert_str(after, &format!("<{prefix}calcPr fullCalcOnLoad=\"1\"/>")),
    }
    Some(book)
}
impl Cell {
    fn xml(&self, prefix: &str, at: Place) -> String {
        let p = prefix;
        let style = if self.look > 0 {
            format!(" s=\"{}\"", self.look)
        } else {
            String::new()
        };
        let formula = self
            .formula
            .as_ref()
            .map(|f| format!("<{p}f>{}</{p}f>", escape(f.as_str())))
            .unwrap_or_default();
        // A result that is no longer right is left out: every program works it out then.
        let (kind, value) = match &self.value {
            _ if self.open && self.formula.is_some() => ("", String::new()),
            Value::Nothing => ("", String::new()),
            Value::Number(n) => ("", n.to_string()),
            Value::Truth(b) => (" t=\"b\"", u8::from(*b).to_string()),
            Value::Error(e) => (" t=\"e\"", e.clone()),
            Value::Text(t) if self.formula.is_some() => {
                (" t=\"str\"", escape(t.as_str()).into_owned())
            }
            Value::Text(t) => {
                // Other control characters would make the file unreadable.
                let text: String = t
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
                    .collect();
                return format!(
                    "<{p}c r=\"{}{}\"{style} t=\"inlineStr\"><{p}is><{p}t xml:space=\"preserve\">{}</{p}t></{p}is></{p}c>",
                    letters(at.1),
                    at.0 + 1,
                    escape(text.as_str())
                );
            }
        };
        let value = if value.is_empty() {
            value
        } else {
            format!("<{p}v>{value}</{p}v>")
        };
        format!(
            "<{p}c r=\"{}{}\"{style}{kind}>{formula}{value}</{p}c>",
            letters(at.1),
            at.0 + 1
        )
    }
}
impl Sheet {
    fn write(&self, xml: &str, changed: &BTreeMap<Place, &Cell>) -> Option<String> {
        let tag = &xml[self.data.tag.clone()];
        let prefix = tag.trim_start_matches('<').split("sheetData").next()?;
        // In the order of the file; what is put in at one place stays in its own order.
        let mut edits: Vec<(Range<usize>, String)> = vec![];
        let mut fresh: BTreeMap<usize, BTreeMap<usize, Vec<String>>> = BTreeMap::new();
        for (p, c) in changed {
            let text = c.xml(prefix, *p);
            if let Some(at) = &c.at {
                edits.push((at.clone(), text));
                continue;
            }
            if c.value == Value::Nothing && c.formula.is_none() {
                continue;
            }
            // Before the next cell of the file in this row, or at the row's end
            let next = self
                .cells
                .range((p.0, p.1 + 1)..(p.0 + 1, 0))
                .find_map(|(_, c)| c.at.as_ref().map(|a| a.start));
            let to = next.or_else(|| self.rows.get(&p.0)?.end).unwrap_or(0);
            fresh
                .entry(p.0)
                .or_default()
                .entry(to)
                .or_default()
                .push(text);
        }
        let mut new_rows: BTreeMap<usize, String> = BTreeMap::new();
        for (row, places) in &fresh {
            match self.rows.get(row) {
                Some(known) => {
                    // Which columns it has is not true any more, and need not be said.
                    let mut head = xml[known.tag.clone()].to_owned();
                    if let Some(from) = head.find(" spans=\"") {
                        let end = from + 8 + head[from + 8..].find('"')? + 1;
                        head.replace_range(from..end, "");
                    }
                    if known.end.is_none() {
                        let cells: String = places.values().flatten().cloned().collect();
                        edits.push((
                            known.tag.clone(),
                            format!("{}>{cells}</{prefix}row>", head.trim_end_matches("/>")),
                        ));
                        continue;
                    }
                    edits.push((known.tag.clone(), head));
                    edits.extend(places.iter().map(|(at, cells)| (*at..*at, cells.concat())));
                }
                None => {
                    let next = self
                        .rows
                        .range(row + 1..)
                        .next()
                        .map(|r| r.1.tag.start)
                        .or(self.data.end)
                        .unwrap_or(0);
                    let cells: String = places.values().flatten().cloned().collect();
                    *new_rows.entry(next).or_default() +=
                        &format!("<{prefix}row r=\"{}\">{cells}</{prefix}row>", row + 1);
                }
            }
        }
        if self.data.end.is_none() {
            let rows: String = new_rows.into_values().collect();
            edits.push((
                self.data.tag.clone(),
                format!("<{prefix}sheetData>{rows}</{prefix}sheetData>"),
            ));
        } else {
            edits.extend(new_rows.into_iter().map(|(at, rows)| (at..at, rows)));
        }
        if !fresh.is_empty() {
            walk(xml, |s| {
                if let Step::Open(e, at, true) = s
                    && e.local_name().as_ref() == "dimension"
                {
                    edits.push((at, String::new()))
                }
            })?;
        }
        // What is put in before something comes first when both begin at one place.
        edits.sort_by_key(|e| (e.0.start, e.0.end));
        let (mut out, mut from) = (String::with_capacity(xml.len() + 1000), 0);
        for (at, text) in edits {
            out.push_str(xml.get(from..at.start)?);
            out.push_str(&text);
            from = at.end;
        }
        out.push_str(xml.get(from..)?);
        Some(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::office::tests::packed;
    fn book() -> Vec<u8> {
        packed(&[
            (
                "[Content_Types].xml",
                r#"<Types><Override PartName="/xl/calcChain.xml" ContentType="x"/></Types>"#,
            ),
            ("xl/calcChain.xml", "<calcChain/>"),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Type="http://x/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://x/worksheet" Target="/xl/worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://x/calcChain" Target="calcChain.xml"/></Relationships>"#,
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="r"><sheets><sheet name="Bütçe" sheetId="7" r:id="rId1"/><sheet name="Son iki" sheetId="8" r:id="rId2"/></sheets><definedNames><definedName name="Oran">Bütçe!$B$3</definedName></definedNames></workbook>"#,
            ),
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>Ay</t></si><si><r><t>To</t></r><r><t>plam</t></r><rPh><t>x</t></rPh></si></sst>",
            ),
            (
                "xl/styles.xml",
                r#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="dd\.mm\.yyyy"/></numFmts><cellStyleXfs><xf numFmtId="9"/></cellStyleXfs><cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="9"/></cellXfs></styleSheet>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><dimension ref="A1:D5"/><sheetData><row r="1" spans="1:3"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row><row r="3"><c r="A3" s="1"><v>46388</v></c><c r="B3" s="2"><v>0.25</v></c><c r="C3"><v>0.30000000000000004</v></c><c r="D3" t="inlineStr"><is><t>a &lt; b</t></is></c></row><row r="4"><c r="C4"><v>10</v></c><c r="D4"><f t="shared" ref="D4:D5" si="0">C4*Oran</f><v>2.5</v></c></row><row r="5"><c r="C5"><v>20</v></c><c r="D5"><f t="shared" si="0"/><v>5</v></c><c r="E5"><f>NOTKNOWN(D5)</f><v>7</v></c></row></sheetData></worksheet>"#,
            ),
            (
                "xl/worksheets/sheet2.xml",
                r#"<worksheet><sheetData><row><c><f>SUM(Bütçe!D4:D5)</f><v>7.5</v></c></row></sheetData></worksheet>"#,
            ),
        ])
    }
    #[test]
    fn what_is_in_it() {
        let b = Workbook::open(&book()).unwrap();
        let row = |s, r: usize| (0..5).map(|c| b.shown(s, (r, c)).0).collect::<Vec<_>>();
        assert_eq!(b.sheets[0].name, "Bütçe");
        assert_eq!(row(0, 0), ["Ay", "", "Toplam", "", ""]);
        assert_eq!(row(0, 2), ["2027-01-01", "25%", "0.3", "a < b", ""]);
        assert_eq!(
            [
                b.content(0, (3, 3)),
                b.content(0, (4, 3)),
                b.content(1, (0, 0))
            ],
            ["=C4*Oran", "=C5*Oran", "=SUM(Bütçe!D4:D5)"]
        );
        assert_eq!((b.sheets[0].height, b.sheets[0].width), (5, 5));
        assert_eq!(
            [0, 25, 26, 701, 702].map(letters),
            ["A", "Z", "AA", "ZZ", "AAA"]
        );
        assert!(Workbook::open(b"no").is_none());
    }
    #[test]
    fn a_change_reaches_every_formula() {
        let mut b = Workbook::open(&book()).unwrap();
        b.set(0, (2, 1), "50%");
        assert_eq!(b.shown(0, (3, 3)), ("5".into(), false));
        assert_eq!(b.shown(1, (0, 0)), ("15".into(), false));
        // One the engine does not know keeps its value, and says that it may be wrong.
        assert_eq!(b.shown(0, (4, 4)), ("7".into(), true));
        b.set(0, (4, 3), "=TOPLA");
        b.set(0, (4, 3), "=MAX(C4;C5;\"a;b\"=\"a\")");
        b.set(0, (2, 0), "02.01.2027");
        b.set(0, (0, 1), "0532 1");
        b.set(0, (7, 1), "a & b");
        b.set(0, (7, 0), "-1.250,5");
        let file = b.save().unwrap();
        let n = Workbook::open(&file).unwrap();
        for at in [
            (2, 0),
            (2, 1),
            (3, 3),
            (4, 3),
            (0, 0),
            (0, 1),
            (0, 2),
            (7, 0),
            (7, 1),
            (3, 2),
        ] {
            assert_eq!(n.shown(0, at).0, b.shown(0, at).0, "{at:?}");
            assert_eq!(n.content(0, at), b.content(0, at), "{at:?}");
        }
        assert_eq!(n.shown(0, (4, 3)).0, "20");
        assert_eq!(n.shown(0, (7, 0)).0, "-1250.5");
        assert_eq!(n.shown(1, (0, 0)).0, "25");
        assert_eq!(n.shown(0, (4, 4)).0, "", "left for Excel");
        let sheet = &n.parts["xl/worksheets/sheet1.xml"];
        assert!(
            !sheet.contains("dimension") && !sheet.contains("spans") && !sheet.contains("shared"),
            "{sheet}"
        );
        assert!(
            sheet.contains(r#"<row r="8"><c r="A8"><v>-1250.5</v></c><c r="B8" t="inlineStr">"#),
            "{sheet}"
        );
        assert!(
            n.parts["xl/workbook.xml"].contains(r#"</definedNames><calcPr fullCalcOnLoad="1"/>"#)
        );
        assert!(
            !n.parts.contains_key("xl/calcChain.xml")
                && !n.parts["[Content_Types].xml"].contains("calcChain")
        );
    }
    #[test]
    fn untouched_is_the_same_file() {
        let file = book();
        let mut b = Workbook::open(&file).unwrap();
        b.set(0, (0, 0), "Ay");
        assert!(!b.is_changed() && b.save().unwrap() == file);
    }
}
