//! The Search workbench inside the shared window (`html_kit::window`). The `SearchSession` lives on the main thread (it
//! is not `Send`); the 100 ms poll is what keeps the live per-file progress of a run moving, and every change is pushed
//! to the page as a message (`Bridge::tick`).

use super::bridge::Bridge;
use super::Launch;
use crate::gpu_viewer::editor::search::SearchSession;
use crate::html_kit::window::{self, Cx, Spec, Workbench};
use serde_json::Value;
use std::time::Duration;

struct Search {
    bridge: Bridge,
    /// Kept so the self test's folder is deleted when the window closes.
    _scratch: Option<tempfile::TempDir>,
}

impl Workbench for Search {
    fn ready(&mut self, message: &Value, selftest: bool) -> Vec<Value> {
        self.bridge.handle(message);
        vec![self.bridge.init_message(selftest)]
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

/// The scratch folder a self test searches: a few files, one word in some of them.
fn selftest_folder() -> Result<tempfile::TempDir, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    for i in 0..12 {
        let body = if i % 2 == 0 { format!("note {i}\nthe quick brown fox with a selftestword in line two\nend\n") } else { format!("note {i}\nnothing to see here\n") };
        std::fs::write(dir.path().join(format!("note-{i:02}.txt")), body).map_err(|e| e.to_string())?;
    }
    Ok(dir)
}

pub(super) fn run(launch: Launch) -> Result<(), String> {
    let spec = Spec {
        protocol: "search",
        global: "search",
        title: "GS Engineering Toolbench - Search",
        name: "Search",
        size: (1280.0, 800.0),
        min_size: (900.0, 600.0),
        selftest_limit: Duration::from_secs(120),
        poll: Some(Duration::from_millis(100)),
        palette: true,
        assets: super::ui::asset,
        data_dir: crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("search-workbench").join("webview"),
    };
    window::run(spec, launch, |launch, _| {
        // The search and index stages are logged like the terminal toolbox's (no paths or terms, see debug_log).
        crate::debug_log::init();
        if launch.selftest.is_some() {
            // Every read pauses, so the run lasts long enough for a progress report to list a file in flight.
            search_core::orchestrator::set_read_pause_ms(700);
            let dir = selftest_folder()?;
            Ok(Search { bridge: Bridge::new(SearchSession::open_scratch(dir.path())?), _scratch: Some(dir) })
        } else {
            Ok(Search { bridge: Bridge::new(SearchSession::open(launch.target.as_deref())?).with_stored_layout(), _scratch: None })
        }
    })
}
