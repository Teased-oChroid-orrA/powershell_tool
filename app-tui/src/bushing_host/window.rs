//! The Bushing workbench inside the shared window (`html_kit::window`). The `BushingSession` lives on the main thread; a
//! 100 ms poll picks up what finishes in the background (edge checks and the FE solve, the case file changing on disk)
//! and every change is pushed to the page as a message (`Bridge::tick`).

use crate::page_host::bridge::Bridge;
use super::Launch;
use crate::gpu_viewer::editor::bushing::BushingSession;
use crate::html_kit::window::{self, Cx, Spec, Workbench};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

struct Bushing {
    bridge: Bridge<BushingSession>,
    /// Kept so the self test's scratch folder is deleted when the window closes.
    _scratch: Option<tempfile::TempDir>,
}

impl Workbench for Bushing {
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
        protocol: "bushing",
        global: "bushing",
        title: "GS Engineering Toolbench - Bushing",
        name: "Bushing",
        size: (1280.0, 800.0),
        min_size: (900.0, 600.0),
        selftest_limit: Duration::from_secs(120),
        poll: Some(Duration::from_millis(100)),
        palette: true,
        assets: super::ui::asset,
        data_dir: crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("bushing-workbench").join("webview"),
    };
    window::run(spec, launch, |launch, _| {
        // A self test works on a scratch case and library: it never reads or writes the person's files.
        if launch.selftest.is_some() {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let mut session = BushingSession::open(&dir.path().join("selftest-case.json"))?;
            session.set_library_dir(dir.path().join("library"));
            Ok(Bushing { bridge: Bridge::new(session), _scratch: Some(dir) })
        } else {
            let case = launch.target.clone().unwrap_or_else(|| PathBuf::from(crate::gpu_viewer::EditorKind::Bushing.default_file()));
            Ok(Bushing { bridge: Bridge::new(BushingSession::open(&case)?).with_stored_units(), _scratch: None })
        }
    })
}
