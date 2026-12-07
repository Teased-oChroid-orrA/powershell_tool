//! The Search session behind the web page, without a window: the page's messages go in, the messages the page needs
//! come out. Everything that decides what the page shows is the session's own `Document`; this file only turns
//! changes of it into small messages, so it is tested headless (`SearchSession::in_memory`).
//!
//! Messages to the page (`t`): `snap` (everything but the rows and the text, with the action table's generation
//! `g`), `rows` (`reset` or `append`), `text` (the selected file's full text), `pal` (the colours).
//! Messages from the page (`op`): `ready`, `act`, `row`, `field`, `card`, `key`, `theme`, `layout`.

use super::model::{self, Actions};
use crate::gpu_viewer::controller::UiAction;
use crate::gpu_viewer::display::{DisplaySettings, PageLayout};
use crate::gpu_viewer::editor::authoring::Authoring;
use crate::gpu_viewer::editor::search::SearchSession;
use crate::gpu_viewer::editor::session::{Key, Mods};
#[cfg(test)]
use crate::gpu_viewer::editor::session::EditorAction;
use crate::gpu_viewer::ui::{DocRow, DocText};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Arc;

/// Action tables kept: a click that was sent from a snapshot the host has already replaced still finds its action.
const TABLES_KEPT: usize = 8;

/// How the rows changed since the last message about them.
#[derive(Debug, PartialEq)]
enum RowChange {
    Same,
    Append(usize),
    Reset,
}

/// What the host keeps of a row the page has: a fingerprint of what the page shows (not the highlight, which the
/// snapshot carries) and the row's own actions. Holding the rows themselves would make the session's row cache copy
/// them all each time it adds one (`Arc::make_mut`).
#[derive(Clone, Debug, PartialEq)]
struct RowKey {
    print: u64,
    select: UiAction,
    open: Option<UiAction>,
}

fn row_key(r: &DocRow) -> RowKey {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&r.cells, &r.sub, &r.badge).hash(&mut h);
    if let Some(c) = &r.cue {
        (&c.text, &c.hint).hash(&mut h);
    }
    for s in &r.snippets {
        (s.line, &s.text, &s.marks).hash(&mut h);
    }
    RowKey { print: h.finish(), select: r.select, open: r.open }
}

fn row_change(sent: &[RowKey], now: &[RowKey]) -> RowChange {
    let common = sent.len().min(now.len());
    if sent[..common] != now[..common] {
        return RowChange::Reset;
    }
    match now.len().cmp(&sent.len()) {
        std::cmp::Ordering::Equal => RowChange::Same,
        std::cmp::Ordering::Greater => RowChange::Append(common),
        std::cmp::Ordering::Less => RowChange::Reset,
    }
}

pub struct Bridge {
    session: SearchSession,
    generation: u64,
    tables: VecDeque<(u64, Vec<UiAction>)>,
    last_snapshot: Option<Value>,
    /// The rows the page has (also where a row's click looks its action up).
    rows: Vec<RowKey>,
    text: Option<DocText>,
    text_id: u64,
    /// `Some(dark)`: the person chose a theme in the page; `None`: the app's own choice (circadian).
    pub dark: Option<bool>,
    /// Where the person left the result and preview cards (the same `display.json` entry the native page used).
    layout: Option<PageLayout>,
    /// Write a changed layout to `display.json` (off in the self test and the tests).
    persist_layout: bool,
}

/// The layout the page sent: `null` (or anything unusable) is the default arrangement.
fn layout_of(v: Option<&Value>) -> Option<PageLayout> {
    let v = v?;
    PageLayout { detail_first: v.get("detailFirst")?.as_bool()?, stacked: v.get("stacked")?.as_bool()?, split: v.get("split")?.as_f64()? as f32 }.sanitized()
}

fn layout_json(l: Option<PageLayout>) -> Value {
    l.map_or(Value::Null, |l| json!({"detailFirst": l.detail_first, "stacked": l.stacked, "split": l.split}))
}

impl Bridge {
    pub fn new(session: SearchSession) -> Self {
        Self { session, generation: 0, tables: VecDeque::new(), last_snapshot: None, rows: Vec::new(), text: None, text_id: 0, dark: None, layout: None, persist_layout: false }
    }

    /// Start from the stored card layout and keep it up to date (the window; the tests and the self test do not).
    pub fn with_stored_layout(mut self) -> Self {
        self.layout = DisplaySettings::path().map(|p| DisplaySettings::load_from(&p)).and_then(|d| d.page_layout).and_then(PageLayout::sanitized);
        self.persist_layout = true;
        self
    }

    /// What the page needs when it loads, besides the snapshots.
    pub fn init_message(&self, selftest: bool) -> Value {
        json!({"t": "init", "selftest": selftest, "layout": layout_json(self.layout)})
    }

    pub fn session(&self) -> &SearchSession {
        &self.session
    }
    pub fn session_mut(&mut self) -> &mut SearchSession {
        &mut self.session
    }

    /// The page has (re)loaded and holds nothing: the next `tick` sends everything.
    pub fn reset(&mut self) {
        self.last_snapshot = None;
        self.rows.clear();
        self.text = None;
    }

    /// Collect finished background work and say what changed. Called about every 100 ms: it is what keeps the live
    /// progress of a run moving.
    pub fn tick(&mut self) -> Vec<Value> {
        self.session.poll();
        let Some(doc) = self.session.document() else { return Vec::new() };
        let mut out = Vec::new();

        let keys: Vec<RowKey> = doc.table.rows.iter().map(row_key).collect();
        let row_msg = match row_change(&self.rows, &keys) {
            RowChange::Same => None,
            RowChange::Append(from) => Some(json!({"t": "rows", "mode": "append", "from": from, "rows": doc.table.rows[from..].iter().map(model::row).collect::<Vec<_>>()})),
            RowChange::Reset => Some(json!({"t": "rows", "mode": "reset", "from": 0, "rows": doc.table.rows.iter().map(model::row).collect::<Vec<_>>()})),
        };
        self.rows = keys;

        let new_text = doc.detail.as_ref().and_then(|d| d.text.as_ref());
        let text_same = match (&self.text, new_text) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(&a.content, &b.content) && Arc::ptr_eq(&a.marks, &b.marks),
            _ => false,
        };
        let text_msg = (!text_same).then(|| {
            self.text_id += 1;
            match new_text {
                Some(t) => {
                    let mut m = model::text(t);
                    m["t"] = json!("text");
                    m["id"] = json!(self.text_id);
                    m
                }
                None => json!({"t": "text", "id": self.text_id, "content": null, "marks": []}),
            }
        });
        self.text = new_text.cloned();

        let mut actions = Actions::default();
        let selected = doc.table.rows.iter().position(|r| r.selected);
        let mut snapshot = model::document(&doc, &mut actions, selected, self.text.as_ref().map(|_| self.text_id));
        snapshot["valueCard"] = self.session.value_card().map_or(Value::Null, |c| model::value_card(&mut actions, &c));
        snapshot["contextMenu"] = model::menu_items(&mut actions, &self.session.context_menu());
        snapshot["status"] = json!(self.session.status());
        snapshot["title"] = json!(self.session.title());
        if self.last_snapshot.as_ref() != Some(&snapshot) {
            self.generation += 1;
            self.tables.push_back((self.generation, actions.into_table()));
            while self.tables.len() > TABLES_KEPT {
                self.tables.pop_front();
            }
            let mut message = snapshot.clone();
            message["t"] = json!("snap");
            message["g"] = json!(self.generation);
            self.last_snapshot = Some(snapshot);
            // Rows and text first, so a snapshot never points at a row or a text the page does not have yet.
            out.extend(row_msg);
            out.extend(text_msg);
            out.push(message);
        } else {
            out.extend(row_msg);
            out.extend(text_msg);
        }
        out
    }

    fn action(&self, generation: u64, index: usize) -> Option<UiAction> {
        self.tables.iter().find(|(g, _)| *g == generation).and_then(|(_, t)| t.get(index)).copied()
    }

    fn act(&mut self, action: UiAction) {
        match action {
            UiAction::Editor(a) => self.session.act(a),
            // The page lays itself out and has no viewer, tabs or panels.
            other => crate::debug_log::log("search page", format!("ignored action {other:?}")),
        }
    }

    /// One message from the page. The effect shows in the next `tick`.
    pub fn handle(&mut self, message: &Value) {
        let num = |name: &str| message.get(name).and_then(Value::as_u64);
        let text = |name: &str| message.get(name).and_then(Value::as_str);
        match text("op").unwrap_or_default() {
            "ready" => self.reset(),
            "act" => {
                if let Some(a) = num("g").zip(num("i")).and_then(|(g, i)| self.action(g, i as usize)) {
                    self.act(a);
                }
            }
            "row" => {
                let Some(row) = num("i").and_then(|i| self.rows.get(i as usize)) else { return };
                let action = match text("what") {
                    Some("open") => row.open.unwrap_or(row.select),
                    _ => row.select,
                };
                self.act(action);
            }
            "field" => {
                if let (Some(id), Some(t)) = (num("id"), text("text")) {
                    self.session.document_field(id as u8, t.to_string());
                }
            }
            "card" => {
                if let (Some(index), Some(t)) = (num("index"), text("text")) {
                    self.session.card_field(index as usize, t.to_string());
                }
            }
            "key" => {
                let mods = Mods { command: message.get("ctrl").and_then(Value::as_bool) == Some(true), shift: message.get("shift").and_then(Value::as_bool) == Some(true) };
                if let Some(key) = text("key").and_then(key_of) {
                    self.session.key(key, mods);
                }
            }
            "layout" => {
                self.layout = layout_of(message.get("layout"));
                if self.persist_layout {
                    if let Some(path) = DisplaySettings::path() {
                        let mut d = DisplaySettings::load_from(&path);
                        d.page_layout = self.layout;
                        if let Err(e) = d.save_to(&path) {
                            crate::debug_log::log("search page", format!("layout not saved: {e}"));
                        }
                    }
                }
            }
            "theme" => self.dark = message.get("dark").and_then(Value::as_bool),
            other => crate::debug_log::log("search page", format!("unknown message {other:?}")),
        }
    }
}

/// The editor key of a DOM `KeyboardEvent.key`.
pub fn key_of(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "Tab" => Key::Tab,
        s if s.chars().count() == 1 => Key::Char(s.chars().next()?),
        _ => return None,
    })
}

#[cfg(test)]
fn search(a: crate::gpu_viewer::editor::search::SearchAct) -> UiAction {
    UiAction::Editor(EditorAction::Search(a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_viewer::editor::search::SearchAct;
    use std::time::{Duration, Instant};

    fn kinds(messages: &[Value]) -> Vec<String> {
        messages.iter().map(|m| m["t"].as_str().unwrap_or("?").to_string()).collect()
    }
    fn snap(messages: &[Value]) -> Option<&Value> {
        messages.iter().rev().find(|m| m["t"] == "snap")
    }
    /// Find the number a snapshot gave to the entry labelled `label` among `buttons`, `chips` and the like.
    fn button(snapshot: &Value, list: &str, label: &str) -> (u64, u64) {
        let e = snapshot[list].as_array().unwrap().iter().find(|e| e["label"] == label).unwrap_or_else(|| panic!("no {label} in {list}: {}", snapshot[list]));
        (snapshot["g"].as_u64().unwrap(), e["action"].as_u64().unwrap())
    }
    fn act(b: &mut Bridge, (g, i): (u64, u64)) {
        b.handle(&json!({"op": "act", "g": g, "i": i}));
    }
    fn files(dir: &std::path::Path, n: usize) {
        for i in 0..n {
            std::fs::write(dir.join(format!("note{i}.txt")), format!("first line\nthe lug fatigue limit is {i} ksi\nlast é😀 line")).unwrap();
        }
    }
    fn run_until(b: &mut Bridge, mut done: impl FnMut(&[Value]) -> bool) -> Vec<Value> {
        let start = Instant::now();
        let mut all = Vec::new();
        loop {
            let m = b.tick();
            let finished = done(&m);
            all.extend(m);
            if finished {
                return all;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "the run did not finish; messages: {:?}; last snapshot: idle {} progress {} stats {} status {}", kinds(&all), all.iter().rev().find(|m| m["t"] == "snap").map_or(Value::Null, |m| m["sidebar"]["idle"].clone()), all.iter().rev().find(|m| m["t"] == "snap").map_or(Value::Null, |m| m["progress"].clone()), all.iter().rev().find(|m| m["t"] == "snap").map_or(Value::Null, |m| m["stats"].clone()), all.iter().rev().find(|m| m["t"] == "snap").map_or(Value::Null, |m| m["status"].clone()));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_snapshot_carries_the_value_card_and_the_context_menu() {
        let mut b = Bridge::new(SearchSession::in_memory());
        let s = snap(&b.tick()).cloned().unwrap();
        assert!(s["valueCard"].is_null(), "no value is being edited");
        let menu = s["contextMenu"].as_array().unwrap();
        assert!(menu.iter().any(|i| i["k"] == "sep"), "separator between the result and report entries: {menu:?}");
        // Saving a preset opens the card with its name field.
        let save = s["sidebar"]["savePreset"].as_u64().unwrap();
        act(&mut b, (s["g"].as_u64().unwrap(), save));
        let s = snap(&b.tick()).cloned().unwrap();
        let card = &s["valueCard"];
        assert!(card["title"].as_str().unwrap().contains("preset"), "{card}");
        assert_eq!(card["rows"][0]["k"], "field");
        assert!(card["apply"].is_u64() && card["cancel"].is_u64());
        b.handle(&json!({"op": "card", "index": 0, "text": "my preset"}));
        let s = snap(&b.tick()).cloned().unwrap();
        assert_eq!(s["valueCard"]["rows"][0]["text"], "my preset", "typing in the card reaches the session");
    }

    #[test]
    fn the_card_layout_is_read_from_the_page_and_clamped() {
        assert_eq!(layout_of(None), None);
        assert_eq!(layout_of(Some(&Value::Null)), None, "null is the default arrangement");
        let l = layout_of(Some(&json!({"detailFirst": true, "stacked": false, "split": 0.99}))).unwrap();
        assert!(l.detail_first && !l.stacked && (l.split - 0.85).abs() < 1e-6, "the split is clamped");
        assert_eq!(layout_of(Some(&json!({"detailFirst": true, "stacked": false}))), None, "a part is missing");
        let mut b = Bridge::new(SearchSession::in_memory());
        b.handle(&json!({"op": "layout", "layout": {"detailFirst": false, "stacked": true, "split": 0.3}}));
        assert_eq!(b.init_message(false)["layout"]["stacked"], true, "a reloaded page gets the layout back");
        b.handle(&json!({"op": "layout", "layout": null}));
        assert!(b.init_message(true)["layout"].is_null());
        assert_eq!(b.init_message(true)["selftest"], true);
    }

    #[test]
    fn the_first_tick_sends_the_idle_page_and_a_quiet_tick_sends_nothing() {
        let mut b = Bridge::new(SearchSession::in_memory());
        let first = b.tick();
        let s = snap(&first).expect("a snapshot");
        assert_eq!(s["sidebar"]["idle"], true, "no search has run");
        assert_eq!(s["inputs"].as_array().unwrap().len(), 2, "folder and find");
        assert!(s["header"]["title"].is_string());
        assert!(!kinds(&first).contains(&"rows".to_string()), "no rows when there is no result");
        assert!(b.tick().is_empty(), "nothing changed, nothing is sent");
        b.reset();
        assert!(snap(&b.tick()).is_some(), "a reloaded page gets everything again");
    }

    #[test]
    fn a_click_finds_its_action_in_the_snapshot_it_came_from() {
        let mut b = Bridge::new(SearchSession::in_memory());
        let first = b.tick();
        let s = snap(&first).unwrap().clone();
        // The Regex switch: off, then on after the click.
        assert_eq!(s["chips"].as_array().unwrap().iter().find(|c| c["label"] == "Regex").unwrap()["checked"], false);
        let regex = button(&s, "chips", "Regex");
        act(&mut b, regex);
        let after = b.tick();
        let s2 = snap(&after).expect("the switch changed the snapshot");
        assert_eq!(s2["chips"].as_array().unwrap().iter().find(|c| c["label"] == "Regex").unwrap()["checked"], true);
        assert!(s2["g"].as_u64() > s["g"].as_u64());
        // A click made on the older snapshot still means the same switch (it turns Regex off again).
        act(&mut b, regex);
        let s3 = b.tick();
        assert_eq!(snap(&s3).unwrap()["chips"].as_array().unwrap().iter().find(|c| c["label"] == "Regex").unwrap()["checked"], false);
        // Numbers the host never handed out do nothing.
        act(&mut b, (999, 0));
        act(&mut b, (s["g"].as_u64().unwrap(), 9999));
        assert!(b.tick().is_empty());
    }

    #[test]
    fn typing_in_a_field_reaches_the_session() {
        let mut b = Bridge::new(SearchSession::in_memory());
        b.tick();
        b.handle(&json!({"op": "field", "id": 1, "text": "lug fatigue"}));
        let m = b.tick();
        let find = snap(&m).unwrap()["inputs"].as_array().unwrap().iter().find(|i| i["label"] == "Find").unwrap().clone();
        assert_eq!(find["text"], "lug fatigue");
    }

    #[test]
    fn a_search_runs_from_idle_through_running_to_finished_with_rows_and_text() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 12);
        let mut b = Bridge::new(SearchSession::in_memory());
        let first = b.tick();
        b.handle(&json!({"op": "field", "id": 0, "text": dir.path().to_string_lossy()}));
        b.handle(&json!({"op": "field", "id": 1, "text": "lug fatigue limit"}));
        let s = snap(&b.tick()).unwrap().clone();
        let run = button(&s, "buttons", s["buttons"][0]["label"].as_str().unwrap());
        drop(first);
        act(&mut b, run);

        let all = run_until(&mut b, |m| m.iter().any(|x| x["t"] == "snap" && x["sidebar"]["idle"] == false && x["progress"]["cancel"].is_null() && x["stats"].as_array().is_some_and(|s| !s.is_empty())));
        let snaps: Vec<&Value> = all.iter().filter(|m| m["t"] == "snap").collect();
        assert!(snaps.iter().any(|s| s["progress"].is_object()), "a snapshot with live progress was sent: {:?}", kinds(&all));
        let last = snaps.last().unwrap();
        assert_eq!(last["sidebar"]["idle"], false);
        assert!(last["stats"].as_array().unwrap().iter().any(|s| s["label"] == "Files with matches" && s["value"] == "12"), "{}", last["stats"]);

        // The rows came as a reset and appends that add up to the 12 files, each with its matching line.
        let mut rows: Vec<Value> = Vec::new();
        for m in all.iter().filter(|m| m["t"] == "rows") {
            let from = m["from"].as_u64().unwrap() as usize;
            if m["mode"] == "reset" {
                assert_eq!(from, 0);
                rows.clear();
            } else {
                assert_eq!(from, rows.len(), "an append continues where the page's rows end");
            }
            rows.extend(m["rows"].as_array().unwrap().iter().cloned());
        }
        assert_eq!(rows.len(), 12);
        assert!(rows[0]["snippets"][0]["text"].as_str().unwrap().contains("lug fatigue limit"));

        // The first row is selected by the session; clicking another row moves the highlight and the text.
        let selected = last["table"]["selected"].as_u64();
        let other = if selected == Some(1) { 2 } else { 1 };
        b.handle(&json!({"op": "row", "i": other, "what": "select"}));
        let after = b.tick();
        let s2 = snap(&after).expect("selection changed the snapshot");
        assert_eq!(s2["table"]["selected"].as_u64(), Some(other));
        assert!(!kinds(&after).contains(&"rows".to_string()), "a new highlight is not a new row list");
        // Nothing is resent while nothing changes (the session shares its text and rows by Arc).
        assert!(b.tick().is_empty(), "a quiet tick after a finished run sends nothing");
    }

    /// Not a test: writes every message of an idle page, a finished search and a search with no hit to the file in
    /// `SEARCH_DUMP`, one JSON message per line, for the page harness (`docs/search-workbench-redesign.md`).
    /// `SEARCH_DUMP=out.jsonl cargo test -p app-tui --lib dump_messages_for_the_page_harness -- --ignored`
    #[test]
    #[ignore]
    fn dump_messages_for_the_page_harness() {
        let Some(out) = std::env::var_os("SEARCH_DUMP") else { return };
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 14);
        let mut b = Bridge::new(SearchSession::in_memory());
        let mut lines: Vec<String> = Vec::new();
        let mut put = |tag: &str, m: &[Value]| lines.extend(m.iter().map(|m| json!({"state": tag, "msg": m}).to_string()));
        put("idle", &b.tick());
        b.handle(&json!({"op": "field", "id": 0, "text": dir.path().to_string_lossy()}));
        for (tag, words) in [("done", "lug fatigue limit"), ("none", "zzqx nothing here")] {
            b.handle(&json!({"op": "field", "id": 1, "text": words}));
            let s = snap(&b.tick()).unwrap().clone();
            let run = button(&s, "buttons", s["buttons"][0]["label"].as_str().unwrap());
            act(&mut b, run);
            let all = run_until(&mut b, |m| m.iter().any(|x| x["t"] == "snap" && x["sidebar"]["idle"] == false && x["progress"]["cancel"].is_null() && x["stats"].as_array().is_some_and(|s| !s.is_empty())));
            put(tag, &all);
        }
        std::fs::write(out, lines.join("\n")).unwrap();
    }

    #[test]
    fn marks_in_the_text_are_utf16_offsets() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 1);
        let mut b = Bridge::new(SearchSession::in_memory());
        b.tick();
        b.handle(&json!({"op": "field", "id": 0, "text": dir.path().to_string_lossy()}));
        b.handle(&json!({"op": "field", "id": 1, "text": "last"}));
        let s = snap(&b.tick()).unwrap().clone();
        let run = button(&s, "buttons", s["buttons"][0]["label"].as_str().unwrap());
        act(&mut b, run);
        let all = run_until(&mut b, |m| m.iter().any(|x| x["t"] == "text" && x["content"].is_string()));
        let text = all.iter().rev().find(|m| m["t"] == "text" && m["content"].is_string()).unwrap();
        let content: Vec<u16> = text["content"].as_str().unwrap().encode_utf16().collect();
        let marks = text["marks"].as_array().unwrap();
        assert!(!marks.is_empty(), "the match is marked");
        for m in marks {
            let (a, z) = (m[0].as_u64().unwrap() as usize, m[1].as_u64().unwrap() as usize);
            let word = String::from_utf16(&content[a..z]).unwrap();
            assert_eq!(word.to_lowercase(), "last", "the mark covers the word after the é and the emoji");
        }
        let snapshot = snap(&all).unwrap();
        assert!(snapshot["detail"]["text"].is_u64(), "the snapshot names the text message");
    }

    #[test]
    fn escape_stops_a_run() {
        let dir = tempfile::tempdir().unwrap();
        files(dir.path(), 200);
        let mut b = Bridge::new(SearchSession::in_memory());
        b.tick();
        b.handle(&json!({"op": "field", "id": 0, "text": dir.path().to_string_lossy()}));
        b.handle(&json!({"op": "field", "id": 1, "text": "lug"}));
        let s = snap(&b.tick()).unwrap().clone();
        let run = button(&s, "buttons", s["buttons"][0]["label"].as_str().unwrap());
        act(&mut b, run);
        let m = b.tick();
        let running = snap(&m).is_some_and(|s| s["buttons"][0]["label"].as_str().is_some_and(|l| l.contains("Stop")));
        b.handle(&json!({"op": "key", "key": "Escape"}));
        let all = run_until(&mut b, |m| m.iter().any(|x| x["t"] == "snap" && x["buttons"][0]["label"].as_str().is_some_and(|l| !l.contains("Stop"))));
        assert!(snap(&all).is_some_and(|s| !s["buttons"][0]["label"].as_str().unwrap().contains("Stop")), "the Stop button is gone after Esc (it was running: {running})");
    }

    #[test]
    fn row_diffs_tell_append_reset_and_same_apart() {
        let row = |name: &str, selected: bool| DocRow {
            cells: vec![name.into()],
            sub: String::new(),
            selected,
            select: search(SearchAct::Run),
            open: None,
            badge: None,
            mark: None,
            cue: None,
            snippets: Vec::new(),
        };
        let keys = |rows: &[DocRow]| rows.iter().map(row_key).collect::<Vec<_>>();
        let a = keys(&[row("a", true), row("b", false)]);
        assert_eq!(row_change(&a, &a), RowChange::Same);
        assert_eq!(row_change(&a, &keys(&[row("a", false), row("b", true)])), RowChange::Same, "only the highlight moved");
        assert_eq!(row_change(&a, &keys(&[row("a", true), row("b", false), row("c", false)])), RowChange::Append(2));
        assert_eq!(row_change(&a, &keys(&[row("a", true)])), RowChange::Reset, "fewer rows");
        assert_eq!(row_change(&a, &keys(&[row("x", true), row("b", false)])), RowChange::Reset, "a changed row");
        assert_eq!(row_change(&[], &a), RowChange::Append(0));
        let mut with_cue = row("a", true);
        with_cue.cue = Some(crate::gpu_viewer::ui::DocCue { text: "2 copies".into(), hint: String::new() });
        assert_eq!(row_change(&a, &keys(&[with_cue, row("b", false)])), RowChange::Reset, "a cue that arrives later is a change");
    }

    #[test]
    fn dom_key_names_map_to_editor_keys() {
        assert_eq!(key_of("Escape"), Some(Key::Escape));
        assert_eq!(key_of("ArrowDown"), Some(Key::Down));
        assert_eq!(key_of("c"), Some(Key::Char('c')));
        assert_eq!(key_of("F5"), None);
        assert_eq!(key_of("Shift"), None);
    }

    #[test]
    fn the_idle_document_uses_only_items_the_page_can_draw() {
        let mut b = Bridge::new(SearchSession::in_memory());
        let m = b.tick();
        let text = snap(&m).unwrap().to_string();
        assert!(!text.contains("\"unsupported\""), "an item kind the page has no drawing for: {text}");
    }
}
