//! A `MaterialsSession` behind the page, without a window: the page's messages go in, the messages the page needs come out
//! (so it is tested headless). The result rows are sent when the list changes; everything else is one small snapshot.
//!
//! To the page (`t`): `init`, `rows {rows}` (one `[catalog index, name, basis, Ftu, Fty, Fbru, E, density, Fty/density,
//! group and spec]` per listed material, in display order), `snap {...}` (`MaterialsSession::snapshot`), `pal`.
//! From the page (`op`): `ready`, `search {text}`, `clearSearch`, `select {row}`, `move {delta}`, `mark {i}` (catalog
//! index), `markCurrent`, `clearMarks`, `compare`, `group {i}`, `basis {key}`, `form {i}`, `floor {id, text}` (empty text
//! drops the limit), `clearFloor {id}`, `clearFacets`, `sort {key}` (the sorted column again reverses it), `esc`,
//! `export` (the window asks where to save), `units {si}`, `theme {dark}`.

use super::session::{basis_of_name, sort_key, MaterialsSession};
use crate::gpu_viewer::display::DisplaySettings;
use serde_json::{json, Value};

pub struct Bridge {
    session: MaterialsSession,
    last_snapshot: Option<Value>,
    last_hits: Option<Vec<usize>>,
    si: bool,
    persist_units: bool,
    /// `Some(dark)`: the person chose a theme in the page; `None`: the app's own choice (circadian).
    pub dark: Option<bool>,
}

impl Bridge {
    pub fn new(session: MaterialsSession) -> Self {
        Self { session, last_snapshot: None, last_hits: None, si: false, persist_units: false, dark: None }
    }

    /// Start in the units last chosen and keep that choice (the window; the tests and the self test do not).
    pub fn with_stored_units(mut self) -> Self {
        self.si = DisplaySettings::path().is_some_and(|p| DisplaySettings::load_from(&p).si);
        self.persist_units = true;
        self
    }

    fn set_units(&mut self, si: bool) {
        if si == self.si {
            return;
        }
        self.si = si;
        self.reset();
        if let Some(path) = DisplaySettings::path().filter(|_| self.persist_units) {
            let mut d = DisplaySettings::load_from(&path);
            d.si = si;
            if let Err(e) = d.save_to(&path) {
                crate::debug_log::log("materials page", format!("units not saved: {e}"));
            }
        }
    }

    pub fn session(&self) -> &MaterialsSession {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut MaterialsSession {
        &mut self.session
    }

    /// The page has (re)loaded and holds nothing: the next `tick` sends everything.
    pub fn reset(&mut self) {
        self.last_snapshot = None;
        self.last_hits = None;
    }

    /// What changed since the last call, as messages; about every 100 ms and after every page message.
    pub fn tick(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        let hits = &self.session.state().hits;
        if self.last_hits.as_ref() != Some(hits) {
            self.last_hits = Some(hits.clone());
            out.push(json!({"t": "rows", "rows": self.session.rows(self.si)}));
        }
        let mut snapshot = self.session.snapshot(self.si);
        if self.last_snapshot.as_ref() != Some(&snapshot) {
            self.last_snapshot = Some(snapshot.clone());
            snapshot["t"] = json!("snap");
            out.push(snapshot);
        }
        out
    }

    /// One message from the page. The effect shows in the next `tick`.
    pub fn handle(&mut self, message: &Value) {
        let num = |name: &str| message.get(name).and_then(Value::as_u64).map(|v| v as usize);
        let text = |name: &str| message.get(name).and_then(Value::as_str);
        let s = &mut self.session;
        match text("op").unwrap_or_default() {
            "ready" => self.reset(),
            "search" => s.search(text("text").unwrap_or_default()),
            "clearSearch" => s.clear_search(),
            "select" => num("row").iter().for_each(|&r| s.select(r)),
            "move" => {
                if let Some(d) = message.get("delta").and_then(Value::as_i64) {
                    s.move_cursor(d.clamp(-1_000_000, 1_000_000) as isize);
                }
            }
            "mark" => num("i").iter().for_each(|&i| s.toggle_mark(i)),
            "markCurrent" => s.mark_current(),
            "clearMarks" => s.clear_marks(),
            "compare" => s.toggle_compare(),
            "group" => num("i").iter().for_each(|&g| s.group(g)),
            "basis" => text("key").and_then(basis_of_name).iter().for_each(|&b| s.basis(b)),
            "form" => num("i").iter().for_each(|&f| s.form(f)),
            "floor" => {
                if let Some(id) = num("id") {
                    let si = self.si;
                    s.set_floor_in(id, text("text").unwrap_or_default(), si);
                }
            }
            "clearFloor" => num("id").iter().for_each(|&id| s.set_floor(id, "")),
            "clearFacets" => s.clear_facets(),
            "sort" => text("key").and_then(sort_key).iter().for_each(|&k| s.sort_by(k)),
            "esc" => s.escape(),
            "units" => self.set_units(message.get("si").and_then(Value::as_bool) == Some(true)),
            "theme" => self.dark = message.get("dark").and_then(Value::as_bool),
            // The window answers `export` (it owns the file dialog).
            "export" => {}
            other => crate::debug_log::log("materials page", format!("unknown message {other:?}")),
        }
    }
}
