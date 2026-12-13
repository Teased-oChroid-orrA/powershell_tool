//! The Lug Analysis workbench inside the shared window (`html_kit::window`). The `LugSession` lives on the main thread; a
//! 100 ms poll picks up what finishes in the background (the analysis, the mesh-size test) and every change is pushed to
//! the page as a message (`Bridge::tick`).

use super::Launch;
use crate::gpu_viewer::editor::lug::LugSession;
use crate::html_kit::window::{self, Cx, Spec, Workbench};
use crate::page_host::bridge::Bridge;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

struct Lug {
    bridge: Bridge<LugSession>,
    /// Kept so the self test's scratch folder is deleted when the window closes.
    _scratch: Option<tempfile::TempDir>,
}

impl Workbench for Lug {
    fn ready(&mut self, message: &Value, selftest: bool) -> Vec<Value> {
        self.bridge.handle(message);
        vec![json!({"t": "init", "selftest": selftest})]
    }
    fn page(&mut self, _: &mut Cx, message: &Value) {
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
        protocol: "lug",
        global: "lug",
        title: "GS Engineering Toolbench - Lug Analysis",
        name: "Lug Analysis",
        size: (1280.0, 800.0),
        min_size: (900.0, 600.0),
        // An analysis is a few seconds in a release build; the self test waits for two and for a re-analysis.
        selftest_limit: Duration::from_secs(240),
        poll: Some(Duration::from_millis(100)),
        palette: true,
        assets: super::ui::asset,
        data_dir: crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("lug-workbench").join("webview"),
    };
    window::run(spec, launch, |launch, _| {
        // A self test works on a scratch case in a temp folder: it never reads or writes the person's files.
        if launch.selftest.is_some() {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let session = LugSession::open(&dir.path().join("selftest-case.json"))?;
            Ok(Lug { bridge: Bridge::new(session), _scratch: Some(dir) })
        } else {
            let case = launch.target.clone().unwrap_or_else(|| PathBuf::from(crate::gpu_viewer::EditorKind::Lug.default_file()));
            Ok(Lug { bridge: Bridge::new(LugSession::open(&case)?).with_stored_units(), _scratch: None })
        }
    })
}
