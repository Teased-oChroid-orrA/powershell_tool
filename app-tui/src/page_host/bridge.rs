//! An editor session (Bushing, Eccentric Bushing) behind the web page, without a window: the page's messages go in, the messages the page needs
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
use crate::gpu_viewer::editor::session::{Key, Mods};
use crate::gpu_viewer::sketch::Sketch;
use crate::search_host::bridge::key_of;
use crate::search_host::model::Actions;
use serde_json::{json, Value};
use std::collections::VecDeque;

/// Action tables kept: a click that was sent from a snapshot the host has already replaced still finds its action.
const TABLES_KEPT: usize = 8;

/// The sketches, their rooms and the text size a layout was made from.
type LaidOut = (Vec<Sketch>, Vec<Option<(f32, f32)>>, Text);

pub struct Bridge<S: Authoring> {
    session: S,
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

impl<S: Authoring> Bridge<S> {
    pub fn new(session: S) -> Self {
        Self { session, generation: 0, tables: VecDeque::new(), last_snapshot: None, panes: Vec::new(), text: Text::default(), laid_out: None, last_scene: None, last_sketch: None, dark: None }
    }

    pub fn session(&self) -> &S {
        &self.session
    }
    pub fn session_mut(&mut self) -> &mut S {
        &mut self.session
    }

    /// The page has (re)loaded and holds nothing: the next `tick` sends everything.
    pub fn reset(&mut self) {
        self.last_snapshot = None;
        self.laid_out = None;
    }

    /// The text size the drawings were last laid out for.
    #[cfg(test)]
    pub(crate) fn text(&self) -> Text {
        self.text
    }

    /// Collect finished background work (checks and solves, the case file changing on disk) and say what
    /// changed. Called about every 100 ms.
    pub fn tick(&mut self) -> Vec<Value> {
        self.session.poll();
        let Some(workbench) = self.session.workbench() else { return Vec::new() };
        let mut out = Vec::new();
        let menus = self.session.menus();
        let value_card = self.session.value_card();
        let hints = self.session.field_hints();
        let parts = Parts { workbench: &workbench, menus: &menus, value_card: value_card.as_ref(), status: self.session.status(), title: self.session.title(), fix: self.session.status_fix(), hints: &hints };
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
                // Whether the colours are the parts (a key the person can recolour) or a field, and the field's unit.
                message["parts"] = json!(self.session.geometry_view());
                message["unit"] = json!(self.session.field_unit(&scene.field_label));
                for f in message["fields"].as_array_mut().into_iter().flatten() {
                    let unit = self.session.field_unit(f["label"].as_str().unwrap_or_default());
                    f["unit"] = json!(unit);
                }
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
            other => crate::debug_log::log("workbench page", format!("ignored action {other:?}")),
        }
    }

    /// Type `text` into the input behind `action`: the page's own edit box replaces the window's prompt. The session's
    /// prompt takes the characters exactly as keys, so the same rules (which characters, what a number is, one undo
    /// step, nothing for an unchanged value) apply as in the native window.
    fn edit(&mut self, action: UiAction, text: &str) {
        let Some(act) = model::typing(action) else { return };
        self.session.act(act);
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
            other => crate::debug_log::log("workbench page", format!("unknown message {other:?}")),
        }
    }
}
