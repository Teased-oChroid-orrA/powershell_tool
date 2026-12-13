//! A `Session` behind the page, without a window: the page's messages go in, the messages the page needs come out.
//!
//! To the page (`t`): `init`, `snap {...}` (`Session::snapshot`), `toast {text}`, `pal`.
//! From the page (`op`): `ready`, `run {id}`, `runAll`, `runChanged`, `cancel`, `remove {id}`, `clear`, `theme {dark}`; the
//! window handles `addFiles`, `addFolder`, `exportReport`, `exportCsv` and `open {id}`, which need dialogs or a process.

use super::session::Session;
use serde_json::{json, Value};

pub struct Bridge {
    pub session: Session,
    sent: Option<u64>,
    toasts: Vec<String>,
    /// `Some(dark)`: the person chose a theme in the page; `None`: the app's own choice (circadian).
    pub dark: Option<bool>,
}

impl Bridge {
    pub fn new(session: Session) -> Self {
        Self { session, sent: None, toasts: Vec::new(), dark: None }
    }

    /// The page has (re)loaded and holds nothing: the next `tick` sends everything.
    pub fn reset(&mut self) {
        self.sent = None;
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push(text.into());
    }

    pub fn handle(&mut self, message: &Value) {
        let id = message.get("id").and_then(Value::as_u64);
        match message.get("op").and_then(Value::as_str).unwrap_or_default() {
            "ready" => self.reset(),
            "run" => {
                if let Some(id) = id {
                    self.session.rerun(id);
                }
            }
            "runAll" => self.session.rerun_all(),
            "runChanged" => self.session.rerun_changed(),
            "cancel" => self.session.cancel(),
            "remove" => {
                if let Some(id) = id {
                    self.session.remove(id);
                }
            }
            "clear" => self.session.clear(),
            "theme" => self.dark = message.get("dark").and_then(Value::as_bool),
            _ => {}
        }
    }

    /// What changed since the last call, as messages. While a batch runs the elapsed time counts, so it is sent each time.
    pub fn tick(&mut self) -> Vec<Value> {
        self.session.poll();
        let mut out = Vec::new();
        if self.sent != Some(self.session.revision) || self.session.running() {
            self.sent = Some(self.session.revision);
            let mut snap = self.session.snapshot();
            snap["t"] = json!("snap");
            out.push(snap);
        }
        out.extend(self.toasts.drain(..).map(|text| json!({"t": "toast", "text": text})));
        out
    }
}
