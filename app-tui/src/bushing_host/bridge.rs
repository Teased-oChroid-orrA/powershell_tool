//! The Bushing session behind the web page, without a window: the page's messages go in, the messages the page needs
//! come out. What the page shows is the session's own `Workbench` (the one the native window draws); this file turns
//! changes of it into a message, so it is tested headless.
//!
//! Messages to the page (`t`): `snap` (the whole case, with the action table's generation `g`), `scene` (the 3D picture),
//! `sketch` (the two drawings laid out for the room the page has), `view` (a standard view to take), `pal` (the colours).
//! Messages from the page (`op`): `ready`, `act {g, i}`, `field {g, i, text}`, `card {index, text}`, `key`, `theme`,
//! `size {panes, charW, lineH}` (the room each drawing has and the page's text size).

use super::draw::{self, Text};
use super::model::{self, Parts};
use crate::gpu_viewer::controller::UiAction;
use crate::gpu_viewer::editor::authoring::Authoring;
use crate::gpu_viewer::editor::bushing::{BushingAct, BushingSession};
use crate::gpu_viewer::editor::session::{EditorAction, Key, Mods};
use crate::gpu_viewer::sketch::Sketch;
use crate::search_host::bridge::key_of;
use crate::search_host::model::Actions;
use crate::toolboxes::bushing::model::FieldRow;
use serde_json::{json, Value};
use std::collections::VecDeque;

/// Action tables kept: a click that was sent from a snapshot the host has already replaced still finds its action.
const TABLES_KEPT: usize = 8;

/// The sketches, their rooms and the text size a layout was made from.
type LaidOut = (Vec<Sketch>, Vec<Option<(f32, f32)>>, Text);

pub struct Bridge {
    session: BushingSession,
    generation: u64,
    tables: VecDeque<(u64, Vec<UiAction>)>,
    last_snapshot: Option<Value>,
    /// The room each drawing has on the page (`None`: not on show) and the page's text size; the drawings are laid out for it.
    panes: Vec<Option<(f32, f32)>>,
    text: Text,
    /// What the drawings were last laid out from, and the messages the page was last sent for the picture and drawings
    /// (kept to send again to a page that reloaded).
    laid_out: Option<LaidOut>,
    last_scene: Option<Value>,
    last_sketch: Option<Value>,
    /// `Some(dark)`: the person chose a theme in the page; `None`: the app's own choice (circadian).
    pub dark: Option<bool>,
}

impl Bridge {
    pub fn new(session: BushingSession) -> Self {
        Self { session, generation: 0, tables: VecDeque::new(), last_snapshot: None, panes: Vec::new(), text: Text::default(), laid_out: None, last_scene: None, last_sketch: None, dark: None }
    }

    pub fn session(&self) -> &BushingSession {
        &self.session
    }
    pub fn session_mut(&mut self) -> &mut BushingSession {
        &mut self.session
    }

    /// The page has (re)loaded and holds nothing: the next `tick` sends everything.
    pub fn reset(&mut self) {
        self.last_snapshot = None;
        self.laid_out = None;
    }

    /// Collect finished background work (edge checks, the FE solve, the case file changing on disk) and say what
    /// changed. Called about every 100 ms.
    pub fn tick(&mut self) -> Vec<Value> {
        self.session.poll();
        let Some(workbench) = self.session.workbench() else { return Vec::new() };
        let mut out = Vec::new();
        let menus = self.session.menus();
        let value_card = self.session.value_card();
        let parts = Parts { workbench: &workbench, menus: &menus, value_card: value_card.as_ref(), status: self.session.status(), title: self.session.title(), fix: self.session.status_fix() };
        let mut actions = Actions::default();
        let snapshot = model::snapshot(&parts, &mut actions);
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
            out.push(message);
        }
        out.extend(self.drawings(&workbench.sketches));
        out
    }

    /// The 3D picture when the inputs changed it, and the drawings when they or their room changed. A page that has just
    /// (re)loaded gets the last of each again.
    fn drawings(&mut self, sketches: &[Sketch]) -> Vec<Value> {
        let mut out = Vec::new();
        if self.session.needs_scene() {
            if let Ok(scene) = self.session.scene() {
                let mut message = draw::scene_message(&scene);
                message["keys"] = json!(self.session.key_labels());
                self.last_scene = Some(message);
                out.extend(self.last_scene.clone());
            }
        } else if self.laid_out.is_none() {
            out.extend(self.last_scene.clone());
        }
        let key = (sketches.to_vec(), self.panes.clone(), self.text);
        if self.laid_out.as_ref() != Some(&key) {
            self.last_sketch = Some(draw::sketches_message(sketches, &self.panes, self.text));
            self.laid_out = Some(key);
            out.extend(self.last_sketch.clone());
        }
        if let Some(view) = self.session.take_view() {
            out.push(json!({"t": "view", "name": format!("{view:?}").to_lowercase()}));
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
            other => crate::debug_log::log("bushing page", format!("ignored action {other:?}")),
        }
    }

    /// Type `text` into the input behind `action`: the page's own edit box replaces the window's prompt. The session's
    /// prompt takes the characters exactly as keys, so the same rules (which characters, what a number is, one undo
    /// step, nothing for an unchanged value) apply as in the native window.
    fn edit(&mut self, action: UiAction, text: &str) {
        let UiAction::Editor(EditorAction::Bushing(act)) = action else { return };
        // A click on the bore, ID and friction rows opens their picker; typing goes straight to the number.
        let act = match act {
            BushingAct::Row(FieldRow::Number(t)) => BushingAct::TypeValue(t),
            other => other,
        };
        self.session.act(EditorAction::Bushing(act));
        if !self.session.prompting() {
            return;
        }
        let none = Mods::default();
        // The prompt starts "fresh": the first key replaces what was there.
        self.session.key(Key::Backspace, none);
        for c in text.chars() {
            self.session.key(Key::Char(c), none);
        }
        self.session.key(Key::Enter, none);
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
            "field" => {
                if let Some(((g, i), t)) = num("g").zip(num("i")).zip(text("text")) {
                    if let Some(a) = self.action(g, i as usize) {
                        self.edit(a, t);
                    }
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
            "size" => {
                let pane = |v: &Value| v.get("w").and_then(Value::as_f64).zip(v.get("h").and_then(Value::as_f64)).map(|(w, h)| (w as f32, h as f32));
                self.panes = message.get("panes").and_then(Value::as_array).map(|a| a.iter().map(pane).collect()).unwrap_or_default();
                let font = |name: &str| message.get(name).and_then(Value::as_f64).filter(|v| (2.0..80.0).contains(v)).map(|v| v as f32);
                if let Some((char_w, line_h)) = font("charW").zip(font("lineH")) {
                    self.text = Text { char_w, line_h };
                }
            }
            "theme" => self.dark = message.get("dark").and_then(Value::as_bool),
            other => crate::debug_log::log("bushing page", format!("unknown message {other:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge() -> (Bridge, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let mut session = BushingSession::open(&dir.path().join("case.json")).unwrap();
        // Never read or write the real library folders.
        session.set_library_dir(dir.path().join("lib"));
        (Bridge::new(session), dir)
    }

    fn snap(b: &mut Bridge) -> Value {
        b.tick().into_iter().find(|m| m["t"] == "snap").expect("a snapshot")
    }

    /// The first input item whose label contains `label`, in the snapshot.
    fn input<'a>(s: &'a Value, label: &str) -> &'a Value {
        s["inputs"].as_array().unwrap().iter().flat_map(|c| c["items"].as_array().unwrap()).find(|i| i["label"].as_str().is_some_and(|l| l.contains(label))).unwrap_or_else(|| panic!("no input {label}"))
    }

    fn click(b: &mut Bridge, s: &Value, action: &Value) {
        b.handle(&json!({"op": "act", "g": s["g"], "i": action}));
    }

    #[test]
    fn the_first_tick_sends_the_whole_case_and_a_quiet_one_nothing() {
        let (mut b, _dir) = bridge();
        let first = b.tick();
        assert_eq!(first.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch"]);
        let s = first[0].clone();
        assert!(s["title"].as_str().unwrap().starts_with("Bushing | "));
        assert_eq!(s["views"].as_array().unwrap().len(), 4);
        assert!(s["results"].as_array().unwrap().iter().any(|c| c["id"] == "bushing-verdict"));
        assert!(s["chips"].as_array().unwrap().iter().any(|c| c["text"].as_str().unwrap().starts_with("REVIEW")), "the default case fails edge sequencing");
        assert!(b.tick().is_empty(), "nothing changed");
        b.handle(&json!({"op": "ready"}));
        let again = b.tick();
        assert_eq!(again.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch"], "a reloaded page gets everything again");
    }

    #[test]
    fn typing_into_an_input_is_one_undoable_edit_and_changes_the_verdict() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let edge = input(&s, "Edge Distance");
        assert_eq!(edge["value"], "0.7500 in");
        b.handle(&json!({"op": "field", "g": s["g"], "i": edge["action"], "text": "1.2"}));
        let s2 = snap(&mut b);
        assert_eq!(input(&s2, "Edge Distance")["value"], "1.2000 in");
        assert!(s2["chips"].as_array().unwrap().iter().any(|c| c["text"] == "PASS"), "{:?}", s2["chips"]);
        assert!(s2["title"].as_str().unwrap().ends_with(" *"), "the case is unsaved now");
        // Undo is in the actions and brings the old value back.
        let undo = s2["actions"].as_array().unwrap().iter().find(|e| e["label"] == "Undo").unwrap();
        assert_eq!(undo["enabled"], true);
        click(&mut b, &s2, &undo["action"]);
        assert_eq!(input(&snap(&mut b), "Edge Distance")["value"], "0.7500 in");
    }

    #[test]
    fn typing_into_the_bore_goes_to_the_number_and_does_not_open_the_picker() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let bore = input(&s, "Bore Diameter");
        b.handle(&json!({"op": "field", "g": s["g"], "i": bore["action"], "text": "0.5100"}));
        let s2 = snap(&mut b);
        assert_eq!(input(&s2, "Bore Diameter")["value"], "0.5100 in");
        assert!(s2["valueCard"].is_null(), "no picker opened");
    }

    #[test]
    fn a_value_that_is_not_a_number_changes_nothing_and_says_so() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let load = input(&s, "Load");
        b.handle(&json!({"op": "field", "g": s["g"], "i": load["action"], "text": "abc"}));
        let s2 = snap(&mut b);
        assert_eq!(input(&s2, "Load")["value"], input(&s, "Load")["value"]);
        assert!(s2["status"].as_str().unwrap().contains("not changed"), "{}", s2["status"]);
    }

    #[test]
    fn clicking_the_bore_row_opens_the_picker_as_a_value_card_and_escape_closes_it() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        click(&mut b, &s, &input(&s, "Bore Diameter")["action"]);
        let s2 = snap(&mut b);
        assert!(!s2["valueCard"].is_null());
        assert!(s2["valueCard"]["rows"].as_array().unwrap().iter().any(|r| r["k"] == "choice"));
        b.handle(&json!({"op": "key", "key": "Escape"}));
        assert!(snap(&mut b)["valueCard"].is_null());
    }

    #[test]
    fn a_stale_or_unknown_action_number_is_ignored() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let before = s.clone();
        b.handle(&json!({"op": "act", "g": 9999, "i": 0}));
        b.handle(&json!({"op": "act", "g": s["g"], "i": 99999}));
        b.handle(&json!({"op": "nonsense"}));
        assert!(b.tick().is_empty(), "{before:?}");
    }

    #[test]
    fn the_action_tables_of_older_snapshots_still_answer() {
        let (mut b, _dir) = bridge();
        let old = snap(&mut b);
        let bore_action = input(&old, "Edge Distance")["action"].clone();
        // The page edits twice from the same snapshot (the second message was sent before the host's reply arrived).
        b.handle(&json!({"op": "field", "g": old["g"], "i": bore_action, "text": "0.9"}));
        b.handle(&json!({"op": "field", "g": old["g"], "i": bore_action, "text": "1.1"}));
        assert_eq!(input(&snap(&mut b), "Edge Distance")["value"], "1.1000 in");
    }

    fn sketch_of(b: &mut Bridge) -> Value {
        b.tick().into_iter().find(|m| m["t"] == "sketch").expect("a sketch message")
    }

    #[test]
    fn the_page_size_message_lays_each_drawing_out_in_its_room() {
        let (mut b, _dir) = bridge();
        assert!(b.tick().iter().any(|m| m["t"] == "sketch"));
        b.handle(&json!({"op": "size", "panes": [{"w": 420.0, "h": 360.0}, {"w": 420.0, "h": 360.0}], "charW": 6.0, "lineH": 13.0}));
        let m = sketch_of(&mut b);
        assert_eq!(m["any"], true);
        let panes = m["panes"].as_array().unwrap();
        assert_eq!(panes.len(), 2);
        for p in panes {
            assert_eq!((p["w"].as_f64(), p["h"].as_f64()), (Some(420.0), Some(360.0)));
            assert!(!p["labels"].as_array().unwrap().is_empty(), "a drawing carries its labels");
            assert!(!p["strokes"].as_array().unwrap().is_empty());
            assert!(p["title"].as_str().is_some());
        }
        assert!(b.tick().iter().all(|m| m["t"] != "sketch"), "the same room lays nothing out again");
    }

    #[test]
    fn a_drawing_that_is_not_on_show_has_no_room_and_no_layout() {
        let (mut b, _dir) = bridge();
        b.tick();
        b.handle(&json!({"op": "size", "panes": [{"w": 420.0, "h": 360.0}, {}], "charW": 6.0, "lineH": 13.0}));
        let panes = sketch_of(&mut b)["panes"].clone();
        assert!(panes[0].is_object() && panes[1].is_null());
        // A room too small to draw in is no room.
        b.handle(&json!({"op": "size", "panes": [{"w": 10.0, "h": 10.0}, {}], "charW": 6.0, "lineH": 13.0}));
        assert!(sketch_of(&mut b)["panes"][0].is_null());
    }

    #[test]
    fn an_absurd_text_size_is_ignored() {
        let (mut b, _dir) = bridge();
        b.tick();
        b.handle(&json!({"op": "size", "panes": [{"w": 420.0, "h": 360.0}, {}], "charW": 0.0, "lineH": 1e9}));
        assert_eq!(b.text, draw::Text::default());
    }

    #[test]
    fn the_scene_is_sent_once_with_its_colour_key_labels_and_reset_view_asks_for_isometric() {
        let (mut b, _dir) = bridge();
        let first = b.tick();
        let scene = first.iter().find(|m| m["t"] == "scene").unwrap();
        assert!(scene["triangles"].as_u64().unwrap() > 0);
        assert_eq!(scene["pos"].as_str().unwrap().len(), scene["n"].as_u64().unwrap() as usize * 16, "12 bytes a vertex in base64");
        assert!(scene["keys"].is_array());
        let s = first.iter().find(|m| m["t"] == "snap").unwrap().clone();
        let reset = s["switches"].as_array().unwrap().iter().find(|e| e["label"] == "Reset view").unwrap();
        click(&mut b, &s, &reset["action"]);
        let out = b.tick();
        let view = out.iter().find(|m| m["t"] == "view").expect("a view message");
        assert_eq!(view["name"], "isometric");
        assert!(out.iter().all(|m| m["t"] != "scene"), "a view change is not a new scene");
    }

    #[test]
    fn the_send_dialog_and_the_cross_check_are_in_the_snapshot() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let send = s["actions"].as_array().unwrap().iter().find(|e| e["label"].as_str().unwrap().starts_with("Send joint")).unwrap();
        click(&mut b, &s, &send["action"]);
        let s2 = snap(&mut b);
        assert_eq!(s2["dialog"]["options"].as_array().unwrap().len(), 3);
        assert!(s["results"].as_array().unwrap().iter().any(|c| c["id"] == "bushing-edge-check"));
        b.handle(&json!({"op": "key", "key": "Escape"}));
        assert!(snap(&mut b)["dialog"].is_null());
    }

    // ---- P3: every feature of the inventory is reachable through the snapshot -------------------------------------

    /// The card `id` in `list` (`results` or `inputs`) of a snapshot.
    fn card_of<'a>(s: &'a Value, list: &str, id: &str) -> &'a Value {
        s[list].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("no card {id}"))
    }
    /// The first item of a card (or a value card) for which `pick` is true.
    fn item_of<'a>(card: &'a Value, key: &str, pick: impl Fn(&Value) -> bool) -> Option<&'a Value> {
        card[key].as_array().unwrap().iter().find(|i| pick(i))
    }
    fn has_text(v: &Value, text: &str) -> bool {
        ["text", "label"].iter().any(|k| v[*k].as_str().is_some_and(|t| t.contains(text)))
    }

    #[test]
    fn the_cross_check_cv_fields_are_typed_numbers_that_are_not_part_of_the_case() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let cv = item_of(card_of(&s, "results", "bushing-edge-check"), "items", |i| i["k"] == "field" && has_text(i, "CV")).expect("a CV field");
        assert_eq!((cv["kind"].as_str(), cv["pick"].as_bool()), (Some("number"), Some(false)));
        b.handle(&json!({"op": "field", "g": s["g"], "i": cv["action"], "text": "15"}));
        let s2 = snap(&mut b);
        let after = item_of(card_of(&s2, "results", "bushing-edge-check"), "items", |i| i["k"] == "field" && i["label"] == cv["label"]).unwrap();
        assert_eq!(after["value"], "15", "{after}");
        assert!(!s2["title"].as_str().unwrap().ends_with(" *"), "a CV is session only: the case stays clean");
    }

    #[test]
    fn a_picker_reaches_its_library_and_back_and_the_forms_are_fields_toggles_and_choices() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        click(&mut b, &s, &input(&s, "Bore Diameter")["action"]);
        let s = snap(&mut b);
        let manage = item_of(&s["valueCard"], "rows", |r| r["k"] == "choice" && r["label"] == "Manage library").expect("Manage library");
        click(&mut b, &s, &manage["action"]);
        let s = snap(&mut b);
        let rows = |s: &Value| s["valueCard"]["rows"].as_array().unwrap().clone();
        for want in ["Add an entry", "Import file", "Import", "Export"] {
            assert!(rows(&s).iter().any(|r| r["label"] == want), "list has {want}");
        }
        assert!(rows(&s).iter().any(|r| r["k"] == "field" && r["label"] == "Search"));
        // Add an entry: the library's form (a field per column, Preferred) and Back to the list.
        let add = rows(&s).into_iter().find(|r| r["label"] == "Add an entry").unwrap();
        click(&mut b, &s, &add["action"]);
        let s = snap(&mut b);
        assert_eq!(s["valueCard"]["title"], "New entry");
        assert!(rows(&s).iter().filter(|r| r["k"] == "field").count() >= 3, "a field per reamer column");
        assert!(rows(&s).iter().any(|r| r["k"] == "toggle" && r["label"] == "Preferred"));
        // A typed field goes to the card, and a bad entry says why instead of saving.
        let first = rows(&s).into_iter().find(|r| r["k"] == "field").unwrap();
        b.handle(&json!({"op": "card", "index": first["index"], "text": "X-test"}));
        assert_eq!(rows(&snap(&mut b)).iter().find(|r| r["k"] == "field").unwrap()["text"], "X-test");
        b.handle(&json!({"op": "key", "key": "Escape"}));
        assert_eq!(snap(&mut b)["valueCard"]["tag"], "saved", "Escape steps back from the form to the list");
        b.handle(&json!({"op": "key", "key": "Escape"}));
        assert_eq!(snap(&mut b)["valueCard"]["title"], "Bore diameter", "and from the list to the picker");
    }

    #[test]
    fn the_inputs_hold_the_advanced_sections_and_the_ways_to_fix_apply_and_undo() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let titles = |s: &Value| s["inputs"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert!(!titles(&s).iter().any(|t| t.contains("Tolerances")), "advanced settings start hidden");
        click(&mut b, &s, &input(&s, "Advanced settings")["action"]);
        let s = snap(&mut b);
        for want in ["Tolerances", "Installation", "OD Geometry", "ID Geometry", "Install Thermal Assist"] {
            assert!(titles(&s).iter().any(|t| t.contains(want)), "{want} in {:?}", titles(&s));
        }
        // The default case fails edge sequencing: the fixes card lists options with the Keep chips and one to apply.
        let fixes = card_of(&s, "results", "bushing-fixes");
        let keep = item_of(fixes, "items", |i| i["k"] == "chips").expect("Keep chips");
        assert_eq!(keep["chips"].as_array().unwrap().len(), 4);
        let apply = item_of(fixes, "items", |i| i["k"] == "line" && has_text(i, "Apply this option")).expect("an option to apply");
        click(&mut b, &s, &apply["action"]);
        let s2 = snap(&mut b);
        let verdict = card_of(&s2, "results", "bushing-verdict");
        assert!(item_of(verdict, "items", |i| has_text(i, "Applied:")).is_some(), "the verdict says what was applied");
        let undo = s2["actions"].as_array().unwrap().iter().find(|e| e["label"] == "Undo").unwrap();
        assert_eq!(undo["enabled"], true, "a fix is one undo step");
        // Why? lists the checks behind the verdict, and hides them again.
        let why = item_of(card_of(&s2, "results", "bushing-verdict"), "items", |i| i["k"] == "verdict").unwrap()["actions"].as_array().unwrap().iter().find(|e| e["label"] == "Why?").cloned().unwrap();
        click(&mut b, &s2, &why["action"]);
        let s3 = snap(&mut b);
        assert!(item_of(card_of(&s3, "results", "bushing-verdict"), "items", |i| has_text(i, "Every check passes") || has_text(i, "x ") || has_text(i, "! ")).is_some());
    }

    #[test]
    fn the_quick_check_runs_in_the_background_and_the_cross_check_card_shows_the_result() {
        let (mut b, _dir) = bridge();
        let s = snap(&mut b);
        let run = item_of(card_of(&s, "results", "bushing-edge-check"), "items", |i| i["k"] == "line" && has_text(i, "Run quick check")).expect("Run quick check");
        click(&mut b, &s, &run["action"]);
        let mut last = Value::Null;
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if let Some(m) = b.tick().into_iter().find(|m| m["t"] == "snap") {
                last = m;
            }
            if !last.is_null() && card_of(&last, "results", "bushing-edge-check")["tag"] == "current" {
                break;
            }
        }
        let card = card_of(&last, "results", "bushing-edge-check");
        assert_eq!(card["tag"], "current", "the check finished");
        assert!(item_of(card, "items", |i| i["k"] == "table" || i["k"] == "compare").is_some(), "the matrix is in the card");
    }

    #[test]
    fn save_and_export_are_actions_whose_result_is_in_the_title_and_the_status() {
        let (mut b, dir) = bridge();
        let s = snap(&mut b);
        let edge = input(&s, "Edge Distance");
        b.handle(&json!({"op": "field", "g": s["g"], "i": edge["action"], "text": "1.1"}));
        let s = snap(&mut b);
        assert!(s["title"].as_str().unwrap().ends_with(" *"));
        let action = |s: &Value, label: &str| s["actions"].as_array().unwrap().iter().find(|e| e["label"] == label).unwrap()["action"].clone();
        click(&mut b, &s, &action(&s, "Save"));
        let s = snap(&mut b);
        assert!(!s["title"].as_str().unwrap().ends_with(" *"), "saved: {}", s["title"]);
        click(&mut b, &s, &action(&s, "Export report"));
        let s = snap(&mut b);
        assert!(s["status"].as_str().unwrap().contains("report"), "{}", s["status"]);
        assert!(std::fs::read_dir(dir.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".report.txt")));
    }
}
