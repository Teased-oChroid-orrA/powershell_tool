//! An editor session (Bushing, Eccentric Bushing, Preload Analysis) behind the web page, without a window: the page's messages go in, the messages the page needs
//! come out. What the page shows is the session's own `Workbench` (the one the native window draws); this file turns
//! changes of it into a message, so it is tested headless.
//!
//! Messages to the page (`t`): `snap` (the whole case, with the action table's generation `g`), `scene` (the 3D picture),
//! `sketch` (the two drawings laid out for the room the page has), `view` (a standard view to take), `pal` (the colours).
//! Messages from the page (`op`): `ready`, `act {g, i}`, `field {g, i, text}`, `card {index, text}`, `key`, `theme`,
//! `size {panes, charW, lineH}` (the room each drawing has and the page's text size), `units {si}` (show SI or US
//! customary; the case stays US, see `si`).

use super::draw::{self, Text};
use super::model::{self, Parts};
use super::sensitivity::SensitivityRunner;
use super::si;
use crate::gpu_viewer::controller::{PageAct, UiAction};
use crate::gpu_viewer::display::DisplaySettings;
use crate::gpu_viewer::editor::authoring::{Authoring, Card, Relevance};
use crate::gpu_viewer::editor::session::{Key, Mods};
use crate::gpu_viewer::menu::{Entry, Item};
use crate::gpu_viewer::sketch::Sketch;
use crate::gpu_viewer::ui::{Compare, CompareRow, DockItem, Workbench};
use crate::gpu_viewer::Scene;
use crate::search_host::bridge::key_of;
use crate::search_host::model::Actions;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Action tables kept: a click that was sent from a snapshot the host has already replaced still finds its action.
const TABLES_KEPT: usize = 8;

/// How often unsaved edits are written to the recovery snapshot (`<case>.recovery.json`).
const RECOVERY_EVERY: Duration = Duration::from_secs(30);

/// One pinned metric captured in both US and SI display forms for A/B comparison.
struct PinnedItem {
    card: String,
    label: String,
    text_us: String,
    text_si: String,
}

/// The sketches, their rooms, the text size and the units a layout was made from.
type LaidOut = (Vec<Sketch>, Vec<Option<(f32, f32)>>, Text, bool);

pub struct Bridge<S: Authoring> {
    session: S,
    generation: u64,
    /// Per generation: its actions, and the unit of each input the page showed in SI.
    tables: VecDeque<(u64, Vec<UiAction>, si::Typed)>,
    last_snapshot: Option<Value>,
    /// The room each drawing has on the page (`None`: not on show) and the page's text size; the drawings are laid out for it.
    panes: Vec<Option<(f32, f32)>>,
    text: Text,
    /// What the drawings were last laid out from, and the messages the page was last sent for the picture and drawings
    /// (kept to send again to a page that reloaded).
    laid_out: Option<LaidOut>,
    last_scene: Option<Value>,
    /// The picture as the session made it, to send again in the other units.
    scene: Option<Scene>,
    repaint_scene: bool,
    /// The page shows SI; kept between runs when `persist_units`.
    si: bool,
    persist_units: bool,
    last_sketch: Option<Value>,
    /// In-memory A/B comparison baseline (`Pin A` / `Unpin`).
    pinned: Option<Vec<PinnedItem>>,
    /// Background local sensitivity runner (`RunSensitivity` / `CancelSensitivity`).
    sensitivity: SensitivityRunner,
    /// `Some(dark)`: the person chose a theme in the page; `None`: the app's own choice (circadian).
    pub dark: Option<bool>,
    recovery_flushed: Instant,
    /// Rejected field edits (`action` id, error text) flushed as `fieldError` messages in `tick`.
    pending_errors: Vec<(u64, String)>,
}

impl<S: Authoring> Bridge<S> {
    pub fn new(session: S) -> Self {
        let sensitivity = SensitivityRunner::new(session.study().is_some());
        Self { session, generation: 0, tables: VecDeque::new(), last_snapshot: None, panes: Vec::new(), text: Text::default(), laid_out: None, last_scene: None, scene: None, repaint_scene: false, si: false, persist_units: false, last_sketch: None, pinned: None, sensitivity, dark: None, recovery_flushed: Instant::now(), pending_errors: Vec::new() }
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
        self.repaint_scene = true;
        if let Some(path) = DisplaySettings::path().filter(|_| self.persist_units) {
            let mut d = DisplaySettings::load_from(&path);
            d.si = si;
            if let Err(e) = d.save_to(&path) {
                crate::debug_log::log("workbench page", format!("units not saved: {e}"));
            }
        }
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
        self.sensitivity.poll();
        self.flush_recovery();
        // While SI is shown the program writes its bare figures and input rows for conversion (`units`).
        let _si = self.si.then(crate::units::Si::showing);
        let Some(mut workbench) = self.session.workbench() else { return Vec::new() };
        self.sensitivity.check_stale(self.si, &workbench.inputs);
        self.attach_compare(&mut workbench);
        self.attach_sensitivity(&mut workbench);
        let mut out: Vec<Value> = self.pending_errors.drain(..).map(|(action, message)| json!({"t": "fieldError", "action": action, "message": message})).collect();
        let mut menus = self.session.menus();
        self.offer_recovery(&mut menus);
        let value_card = self.session.value_card();
        let hints = self.session.field_hints();
        let focus_tab = self.session.focus_tab();
        let parts = Parts { workbench: &workbench, menus: &menus, value_card: value_card.as_ref(), status: self.session.status(), title: self.session.title(), fix: self.session.status_fix(), hints: &hints, focus_tab };
        let mut actions = Actions::default();
        let mut snapshot = model::snapshot(&parts, &mut actions);
        let typed = if self.si { si::typed_units(&snapshot) } else { si::Typed::new() };
        snapshot["si"] = json!(self.si);
        if self.si {
            si::snapshot(&mut snapshot);
            snapshot["units"] = json!(si::UNITS_LINE);
        }
        if self.last_snapshot.as_ref() != Some(&snapshot) {
            self.generation += 1;
            self.tables.push_back((self.generation, actions.into_table(), typed));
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

    fn recovery_path(&self) -> std::path::PathBuf {
        self.session.path().with_extension("recovery.json")
    }

    /// Every 30 s, write unsaved edits next to the case file so a crash loses at most that much (the native window did the
    /// same). A session with no snapshot to give (`recovery_json` fails) writes nothing.
    fn flush_recovery(&mut self) {
        if self.recovery_flushed.elapsed() < RECOVERY_EVERY {
            return;
        }
        self.recovery_flushed = Instant::now();
        if !self.session.dirty() {
            return;
        }
        if let Ok(json) = self.session.recovery_json() {
            if let Err(e) = crate::persistence::write(self.recovery_path(), json) {
                self.session.set_status(format!("Recovery snapshot failed: {e}"));
            }
        }
    }

    /// The 30 s are up: write the snapshot now (a test cannot wait for them).
    #[cfg(test)]
    pub(crate) fn flush_recovery_now(&mut self) {
        self.recovery_flushed = Instant::now().checked_sub(RECOVERY_EVERY).expect("the clock is past 30 s");
        self.flush_recovery();
    }

    /// File > Restore recovery snapshot, enabled when a snapshot exists and nothing is computing.
    fn offer_recovery(&self, menus: &mut [crate::gpu_viewer::menu::Menu]) {
        let Some(file) = menus.iter_mut().find(|m| m.title == "File") else { return };
        let rule = if self.session.solving() {
            Err("a computation is running".into())
        } else if !self.recovery_path().is_file() {
            Err("no recovery snapshot".into())
        } else {
            Ok(())
        };
        file.items.push(Item::Entry(Entry::new("Restore recovery snapshot", "", UiAction::RestoreRecovery).when(rule)));
    }

    /// The 3D picture when the inputs changed it, and the drawings when they or their room changed. A page that has just
    /// (re)loaded gets the last of each again.
    fn drawings(&mut self, sketches: &[Sketch]) -> Vec<Value> {
        let mut out = Vec::new();
        let fresh = self.laid_out.is_none();
        let renew = self.session.needs_scene();
        if renew {
            self.scene = self.session.scene().ok();
        }
        let repaint = std::mem::take(&mut self.repaint_scene);
        match self.scene.as_ref().filter(|_| renew || repaint) {
            Some(scene) => {
                self.last_scene = Some(self.scene_message(scene));
                out.extend(self.last_scene.clone());
            }
            None if self.laid_out.is_none() => out.extend(self.last_scene.clone()),
            None => {}
        }
        let key = (sketches.to_vec(), self.panes.clone(), self.text, self.si);
        if self.laid_out.as_ref() != Some(&key) {
            let shown = if self.si { si::sketches(sketches) } else { sketches.to_vec() };
            self.last_sketch = Some(draw::sketches_message(&shown, &self.panes, self.text));
            self.laid_out = Some(key);
            out.extend(self.last_sketch.clone());
        }
        // A page that has just loaded looks from the workbench's own starting view (Lug: front, the lug is flat).
        let view = self.session.take_view().or_else(|| if fresh { self.session.initial_view() } else { None });
        if let Some(view) = view {
            out.push(json!({"t": "view", "name": format!("{view:?}").to_lowercase()}));
        }
        out
    }

    fn scene_message(&self, scene: &Scene) -> Value {
        let converted = self.si.then(|| {
            let mut s = scene.clone();
            si::scene(&mut s, |label| self.session.field_unit(label));
            s
        });
        let shown = converted.as_ref().unwrap_or(scene);
        let unit = |label: &str| {
            let us = self.session.field_unit(label);
            crate::units::named(&us).filter(|_| self.si).map_or(us, |u| u.si.to_string())
        };
        let mut message = draw::scene_message(shown);
        message["keys"] = json!(self.session.key_labels());
        if let Some((first, opacity)) = self.session.translucent() {
            message["translucent"] = json!({"first": first, "opacity": opacity});
        }
        // Whether the colours are the parts (a key the person can recolour) or a field, and the field's unit.
        message["parts"] = json!(self.session.geometry_view());
        // The unit is the field's by its US name: the conversion changes figures, not names.
        message["unit"] = json!(unit(&scene.field_label));
        for (f, from) in message["fields"].as_array_mut().into_iter().flatten().zip(&scene.fields) {
            f["unit"] = json!(unit(&from.label));
        }
        message
    }

    fn action(&self, generation: u64, index: usize) -> Option<(UiAction, Option<(&'static crate::units::Unit, bool)>)> {
        let (_, actions, typed) = self.tables.iter().find(|(g, ..)| *g == generation)?;
        actions.get(index).map(|a| (*a, typed.get(&(index as u64)).copied()))
    }

    fn act(&mut self, action: UiAction) {
        match action {
            UiAction::Editor(a) => self.session.act(a),
            UiAction::Page(p) => match p {
                PageAct::Pin => self.pin_current(),
                PageAct::Unpin => self.pinned = None,
                PageAct::RunSensitivity => self.start_sensitivity(),
                PageAct::CancelSensitivity => self.sensitivity.cancel(),
            },
            UiAction::RestoreRecovery => {
                let message = match self.session.restore_recovery() {
                    Ok(()) => "Recovered model as an unsaved edit; review then Save.".into(),
                    Err(e) => format!("Recovery failed: {e}"),
                };
                self.session.set_status(message);
            }
            // The page lays itself out and has no viewer, tabs or panels.
            other => crate::debug_log::log("workbench page", format!("ignored action {other:?}")),
        }
    }

    /// Type `text` into the input behind `action`: the page's own edit box replaces the window's prompt. The session's
    /// prompt takes the characters exactly as keys, so the same rules (which characters, what a number is, one undo
    /// step, nothing for an unchanged value) apply as in the native window.
    /// A figure typed into an SI field (`unit`, a temperature difference or not) is converted to the case's units first.
    fn edit(&mut self, action_id: u64, action: UiAction, text: &str, unit: Option<(&'static crate::units::Unit, bool)>) {
        let Some(act) = model::typing(action) else { return };
        // The prompts skip characters they do not take, so "1/4" would become 14: refuse what is not a number.
        let number = unit.map_or(text, |(u, _)| text.trim().trim_end_matches(u.si)).trim();
        if model::is_number(action) && !number.parse::<f64>().is_ok_and(f64::is_finite) {
            let msg = format!("{:?} is not a number; not changed.", text.trim());
            self.session.set_status(msg.clone());
            self.pending_errors.push((action_id, msg));
            return;
        }
        let converted = unit.map(|(u, delta)| crate::units::to_us(text, u, delta));
        let text = converted.as_deref().unwrap_or(text);
        let before_status = self.session.status();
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
        let after_status = self.session.status();
        if after_status != before_status && (after_status.contains("not ") || after_status.contains("must ") || after_status.contains("Invalid") || after_status.contains("cannot")) {
            self.pending_errors.push((action_id, after_status));
        }
    }

    /// One message from the page. The effect shows in the next `tick`.
    pub fn handle(&mut self, message: &Value) {
        let num = |name: &str| message.get(name).and_then(Value::as_u64);
        let text = |name: &str| message.get(name).and_then(Value::as_str);
        match text("op").unwrap_or_default() {
            "ready" => self.reset(),
            "act" => {
                if let Some((a, _)) = num("g").zip(num("i")).and_then(|(g, i)| self.action(g, i as usize)) {
                    self.act(a);
                }
            }
            "field" => {
                if let Some(((g, i), t)) = num("g").zip(num("i")).zip(text("text")) {
                    if let Some((a, unit)) = self.action(g, i as usize) {
                        self.edit(i, a, t, unit);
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
            "units" => self.set_units(message.get("si").and_then(Value::as_bool) == Some(true)),
            "theme" => self.dark = message.get("dark").and_then(Value::as_bool),
            other => crate::debug_log::log("workbench page", format!("unknown message {other:?}")),
        }
    }

    fn pin_current(&mut self) {
        let Some(wb_us) = self.session.workbench() else { return };
        let us = extract_items(&wb_us, false);
        let si_map: HashMap<(String, String), String> = {
            let _si = crate::units::Si::showing();
            let Some(wb_si) = self.session.workbench() else { return };
            extract_items(&wb_si, true)
                .into_iter()
                .map(|(c, l, v)| ((c, l), v))
                .collect()
        };
        self.pinned = Some(
            us.into_iter()
                .map(|(card, label, text_us)| {
                    let text_si = si_map
                        .get(&(card.clone(), label.clone()))
                        .cloned()
                        .unwrap_or_else(|| si_text(&text_us, &label, &card));
                    PinnedItem { card, label, text_us, text_si }
                })
                .collect(),
        );
    }

    fn attach_compare(&self, workbench: &mut Workbench) {
        if workbench.results.is_empty() {
            return;
        }
        let Some(pinned) = &self.pinned else {
            let chips = DockItem::Chips {
                label: "A / B".into(),
                chips: vec![Entry::new("Pin A", "", UiAction::Page(PageAct::Pin))],
            };
            workbench.results.push(Card::new("ab-compare", "A / B Compare", Relevance::Info, vec![chips]).folded());
            return;
        };
        let current = extract_items(workbench, self.si);
        let mut cur_map: HashMap<(String, String), String> = HashMap::new();
        for (card, label, value) in current {
            cur_map.entry((card, label)).or_insert(value);
        }
        let mut rows = Vec::new();
        for p in pinned {
            let a = if self.si { &p.text_si } else { &p.text_us };
            let Some(b) = cur_map.get(&(p.card.clone(), p.label.clone())) else { continue };
            if a != b {
                rows.push(CompareRow {
                    title: p.label.clone(),
                    detail: p.card.clone(),
                    values: vec![a.clone(), b.clone(), delta_text(a, b)],
                    governing: false,
                    bar: None,
                    chip: None,
                    dim: false,
                });
            }
        }
        let summary = pinned
            .iter()
            .filter(|p| p.card.contains("Geometry") || p.card.contains("Fit") || p.card.contains("Load") || p.card.contains("Inputs"))
            .take(3)
            .map(|p| format!("{}: {}", p.label, if self.si { &p.text_si } else { &p.text_us }))
            .collect::<Vec<_>>()
            .join(" · ");
        let base_note = if summary.is_empty() { String::new() } else { format!(" (Baseline: {summary})") };
        let footer = if rows.is_empty() {
            format!("No differences from pinned A.{base_note}")
        } else {
            format!("{} changed from pinned A{base_note}", rows.len())
        };
        let chips = DockItem::Chips {
            label: "A / B".into(),
            chips: vec![
                Entry::new("Pin A", "", UiAction::Page(PageAct::Pin)),
                Entry::new("Unpin", "", UiAction::Page(PageAct::Unpin)),
            ],
        };
        let compare = DockItem::Compare(Box::new(Compare {
            heads: vec!["Metric".into(), "A".into(), "B".into(), "\u{394}".into()],
            rows,
            footer,
        }));
        let card = Card::new("ab-compare", "A / B Compare", Relevance::Info, vec![chips, compare]);
        workbench.results.insert(1, card);
    }

    fn start_sensitivity(&mut self) {
        let Some(study) = self.session.study() else { return };
        let inputs = {
            let _si = self.si.then(crate::units::Si::showing);
            self.session.workbench().map(|w| w.inputs).unwrap_or_default()
        };
        self.sensitivity.start(study, self.si, inputs);
    }

    fn attach_sensitivity(&self, workbench: &mut Workbench) {
        if let Some(card) = self.sensitivity.card() {
            workbench.results.push(card);
        }
    }
}

fn si_text(s: &str, label: &str, card: &str) -> String {
    let delta = crate::units::is_difference(label) || crate::units::is_difference(card);
    crate::units::unit_list(s).unwrap_or_else(|| crate::units::to_si(s, delta))
}

fn si_figure(value: &str, unit: &str, label: &str, card: &str) -> String {
    if unit.is_empty() {
        si_text(value, label, card)
    } else if let Some(u) = crate::units::named(unit) {
        format!("{} {}", crate::units::bare(value, u), u.si)
    } else {
        format!("{value} {unit}")
    }
}

fn extract_items(wb: &Workbench, si: bool) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for card in wb.results.iter().chain(wb.inputs.iter()) {
        if card.id == "ab-compare" || card.id == "sensitivity" {
            continue;
        }
        for item in &card.items {
            match item {
                DockItem::Field { label, value, .. } => {
                    let lbl = label.trim_start_matches("! ").to_string();
                    let val = if si { si_text(value, &lbl, &card.title) } else { value.clone() };
                    out.push((card.title.clone(), lbl, val));
                }
                DockItem::Figures(list) => {
                    for f in list {
                        let raw = if f.unit.is_empty() { f.value.clone() } else { format!("{} {}", f.value, f.unit) };
                        let val = if si { si_figure(&f.value, &f.unit, &f.label, &card.title) } else { raw };
                        out.push((card.title.clone(), f.label.clone(), val));
                    }
                }
                DockItem::Stat { label, value, .. } => {
                    let val = if si { si_text(value, label, &card.title) } else { value.clone() };
                    out.push((card.title.clone(), label.clone(), val));
                }
                DockItem::Bars { rows, .. } => {
                    for r in rows {
                        let val = if si { si_text(&r.text, &r.label, &card.title) } else { r.text.clone() };
                        out.push((card.title.clone(), r.label.clone(), val));
                    }
                }
                DockItem::Verdict { headline, detail, .. } => {
                    let raw = if detail.is_empty() { headline.clone() } else { format!("{headline} {detail}") };
                    let val = if si { si_text(&raw, "Verdict", &card.title) } else { raw };
                    out.push((card.title.clone(), "Verdict".to_string(), val));
                }
                _ => {}
            }
        }
    }
    out
}

fn parse_num_unit(s: &str) -> Option<(f64, usize, &str)> {
    let t = s.trim();
    let bytes = t.as_bytes();
    let mut i = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let mut digits = 0usize;
    let mut dp = 0usize;
    let mut in_frac = false;
    while i < bytes.len() {
        match bytes[i] {
            b'0'..=b'9' => {
                digits += 1;
                if in_frac {
                    dp += 1;
                }
                i += 1;
            }
            b',' if !in_frac => i += 1,
            b'.' if !in_frac => {
                in_frac = true;
                i += 1;
            }
            _ => break,
        }
    }
    if digits == 0 {
        return None;
    }
    let val = t[..i].replace(',', "").parse::<f64>().ok().filter(|v| v.is_finite())?;
    Some((val, dp, t[i..].trim()))
}

fn delta_text(a: &str, b: &str) -> String {
    if let (Some((va, dpa, ua)), Some((vb, dpb, ub))) = (parse_num_unit(a), parse_num_unit(b)) {
        if ua == ub {
            let diff = vb - va;
            let dp = dpa.max(dpb);
            let sign = if diff >= 0.0 { "+" } else { "" };
            return if ua.is_empty() {
                format!("{sign}{diff:.dp$}")
            } else {
                format!("{sign}{diff:.dp$} {ua}")
            };
        }
    }
    "changed".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_viewer::editor::bushing::BushingSession;

    fn snap(b: &mut Bridge<BushingSession>) -> Value {
        b.reset();
        b.tick().into_iter().find(|m| m["t"] == "snap").expect("snap")
    }

    fn find_chip_action(s: &Value, label: &str) -> Option<u64> {
        for c in s["results"].as_array()? {
            for it in c["items"].as_array()? {
                if it["k"] == "chips" {
                    for ch in it["chips"].as_array()? {
                        if ch["label"] == label {
                            return ch["action"].as_u64();
                        }
                    }
                }
            }
        }
        None
    }

    #[test]
    fn pin_and_unpin_ab_compare_works_in_us_and_si() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bridge::new(BushingSession::open(&dir.path().join("ab.json")).unwrap());
        let s0 = snap(&mut b);
        let pin_act = find_chip_action(&s0, "Pin A").expect("Pin A chip on first results card");

        // Pin A, then change Bore diameter in inputs.
        b.handle(&json!({"op": "act", "g": s0["g"], "i": pin_act}));
        let s1 = snap(&mut b);
        assert_eq!(s1["results"][1]["id"], "ab-compare");
        assert!(find_chip_action(&s1, "Unpin").is_some());

        // Find Bore diameter field action in inputs and change it.
        let bore_field = s1["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["items"].as_array().unwrap())
            .find(|it| it["k"] == "field" && it["label"] == "Bore Diameter")
            .expect("Bore Diameter field")
            .clone();
        b.handle(&json!({"op": "field", "g": s1["g"], "i": bore_field["action"], "text": "0.625"}));
        let s2 = snap(&mut b);
        let cmp = s2["results"][1]["items"].as_array().unwrap().iter().find(|it| it["k"] == "compare").expect("compare item");
        assert_eq!(cmp["heads"], json!(["Metric", "A", "B", "\u{394}"]));
        let bore_row = cmp["rows"].as_array().unwrap().iter().find(|r| r["title"] == "Bore Diameter").expect("Bore Diameter diff row");
        assert!(bore_row["values"][2].as_str().unwrap().contains("in"), "{bore_row}");

        // Switch to SI: A, B, and delta all show in mm.
        b.handle(&json!({"op": "units", "si": true}));
        let s_si = snap(&mut b);
        let cmp_si = s_si["results"][1]["items"].as_array().unwrap().iter().find(|it| it["k"] == "compare").expect("compare item in SI");
        let bore_si = cmp_si["rows"].as_array().unwrap().iter().find(|r| r["title"] == "Bore Diameter").expect("Bore Diameter diff row in SI");
        assert!(bore_si["values"][0].as_str().unwrap().contains("mm"), "{bore_si}");
        assert!(bore_si["values"][1].as_str().unwrap().contains("mm"), "{bore_si}");
        assert!(bore_si["values"][2].as_str().unwrap().contains("mm"), "{bore_si}");

        // Unpin removes the compare table and leaves only the Pin A chip.
        let unpin_act = find_chip_action(&s_si, "Unpin").expect("Unpin chip");
        b.handle(&json!({"op": "act", "g": s_si["g"], "i": unpin_act}));
        let s3 = snap(&mut b);
        assert!(s3["results"][1]["items"].as_array().unwrap().iter().all(|it| it["k"] != "compare"));
        assert!(find_chip_action(&s3, "Unpin").is_none());
        assert!(find_chip_action(&s3, "Pin A").is_some());
    }
}
