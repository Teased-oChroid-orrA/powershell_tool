//! The Material Lookup workbench inside the shared window (`html_kit::window`). The session lives on the main thread; the
//! page asks and the program answers (no poll: nothing runs in the background), and every change is pushed to the page
//! as a message (`Bridge::tick`, which the window also calls after each page message).

use super::bridge::Bridge;
use super::session::MaterialsSession;
use super::Launch;
use crate::html_kit::window::{self, Cx, Spec, Workbench};
use serde_json::{json, Value};
use std::time::Duration;

struct Materials {
    bridge: Bridge,
    /// The self test's scratch folder (it exports there, never to a place the person chose); deleted on close.
    scratch: Option<tempfile::TempDir>,
}

impl Materials {
    /// Export: ask where the report goes (a self test uses its scratch folder) and write it.
    fn export(&mut self, cx: &Cx) {
        let path = match &self.scratch {
            Some(dir) => Some(dir.path().join("material-lookup.txt")),
            None => {
                let mut dialog = cx.dialog().set_title("Save the materials report").set_file_name("material-lookup.txt").add_filter("Text", &["txt"]);
                if let Some(dir) = crate::paths::app_data_dir().map(|d| d.join("reports")).filter(|d| std::fs::create_dir_all(d).is_ok()) {
                    dialog = dialog.set_directory(dir);
                }
                dialog.save_file()
            }
        };
        if let Some(path) = path {
            self.bridge.session_mut().export_to(&path);
        }
    }
}

impl Workbench for Materials {
    fn ready(&mut self, message: &Value, selftest: bool) -> Vec<Value> {
        self.bridge.handle(message);
        vec![json!({"t": "init", "selftest": selftest})]
    }
    fn page(&mut self, cx: &mut Cx, message: &Value) {
        if message.get("op").and_then(Value::as_str) == Some("export") {
            self.export(cx);
        }
        self.bridge.handle(message);
    }
    fn tick(&mut self) -> Vec<Value> {
        self.bridge.tick()
    }
    fn dark(&self) -> Option<bool> {
        self.bridge.dark
    }
}

pub(super) fn run(launch: Launch) -> Result<(), String> {
    let spec = Spec {
        protocol: "materials",
        global: "materials",
        title: "GS Engineering Toolbench - Material Lookup",
        name: "Material Lookup",
        size: (1280.0, 800.0),
        min_size: (860.0, 560.0),
        selftest_limit: Duration::from_secs(60),
        poll: None,
        palette: true,
        assets: super::ui::asset,
        data_dir: crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("materials-workbench").join("webview"),
    };
    window::run(spec, launch, |launch, _| {
        let scratch = if launch.selftest.is_some() { Some(tempfile::tempdir().map_err(|e| e.to_string())?) } else { None };
        let bridge = if launch.selftest.is_some() {
            Bridge::new(MaterialsSession::default())
        } else {
            Bridge::new(MaterialsSession::default()).with_stored_units()
        };
        Ok(Materials { bridge, scratch })
    })
}
