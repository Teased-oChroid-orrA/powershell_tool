//! The Preload Analysis workbench inside the shared window (`html_kit::window`). The `PreloadSession` lives on the main
//! thread; a 100 ms poll picks up the member finite-element model finishing in the background and every change is pushed
//! to the page as a message (`Bridge::tick`).

use super::Launch;
use crate::gpu_viewer::editor::preload::PreloadSession;
use crate::html_kit::window::{self, Cx, Spec, Workbench};
use crate::page_host::bridge::Bridge;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

struct Preload {
    bridge: Bridge<PreloadSession>,
    /// Kept so the self test's scratch folder is deleted when the window closes.
    _scratch: Option<tempfile::TempDir>,
}

impl Workbench for Preload {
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
        protocol: "preload",
        global: "preload",
        title: "GS Engineering Toolbench - Preload Analysis",
        name: "Preload Analysis",
        size: (1280.0, 800.0),
        min_size: (900.0, 600.0),
        selftest_limit: Duration::from_secs(90),
        poll: Some(Duration::from_millis(100)),
        palette: true,
        assets: super::ui::asset,
        data_dir: crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("preload-workbench").join("webview"),
    };
    window::run(spec, launch, |launch, _| {
        // A self test works on a scratch case: it never reads or writes the person's files.
        if launch.selftest.is_some() {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let session = PreloadSession::open(&dir.path().join("selftest-case.json"))?;
            Ok(Preload { bridge: Bridge::new(session), _scratch: Some(dir) })
        } else {
            let case = launch.target.clone().unwrap_or_else(|| PathBuf::from(crate::gpu_viewer::EditorKind::Preload.default_file()));
            Ok(Preload { bridge: Bridge::new(PreloadSession::open(&case)?).with_stored_units(), _scratch: None })
        }
    })
}
