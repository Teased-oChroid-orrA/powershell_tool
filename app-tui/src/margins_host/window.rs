//! The Margin Summary inside the shared window (`html_kit::window`). The session lives on the main thread and its worker
//! runs the cases; the poll timer takes their answers.

use super::bridge::Bridge;
use super::report;
use super::session::Session;
use super::Launch;
use crate::gpu_viewer::editor::rollup::Kind;
use crate::html_kit::window::{self, Cx, Spec, Workbench};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Margins {
    bridge: Bridge,
    /// The self test's scratch folder (its cases and exports live there); deleted on close.
    scratch: Option<tempfile::TempDir>,
}

impl Margins {
    fn save(&mut self, cx: &Cx, name: &str, filter: (&str, &str), text: String) {
        let path = match &self.scratch {
            Some(dir) => Some(dir.path().join(name)),
            None => cx.dialog().set_title("Save the margin summary").set_file_name(name).add_filter(filter.0, &[filter.1]).save_file(),
        };
        let Some(path) = path else { return };
        match report::write(&path, &text) {
            Ok(()) => self.bridge.toast(format!("Saved {}", path.display())),
            Err(why) => self.bridge.toast(why),
        }
    }

    /// Open the case in its workbench, in a process of its own.
    fn open(&mut self, id: u64) {
        let Some((path, kind)) = self.bridge.session.rows.iter().find(|r| r.id == id).and_then(|r| r.kind.map(|k| (r.path.clone(), k))) else { return };
        if let Err(why) = spawn_workbench(kind, &path) {
            self.bridge.toast(format!("{} did not start: {why}", kind.label()));
        }
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if path.is_dir() {
                self.bridge.session.add_folder(&path);
            } else {
                self.bridge.session.add_file(&path);
            }
        }
    }
}

fn spawn_workbench(kind: Kind, path: &Path) -> std::io::Result<()> {
    let mut child = std::process::Command::new(std::env::current_exe()?).arg(kind.editor().flag()).arg(path).spawn()?;
    // Reap it when it ends; the workbench outlives this handle either way.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl Workbench for Margins {
    fn ready(&mut self, message: &Value, selftest: bool) -> Vec<Value> {
        self.bridge.handle(message);
        vec![json!({"t": "init", "selftest": selftest})]
    }
    fn page(&mut self, cx: &mut Cx, message: &Value) {
        match message.get("op").and_then(Value::as_str).unwrap_or_default() {
            "addFiles" => {
                if let Some(files) = cx.dialog().set_title("Add case files").add_filter("Case files", &["json"]).pick_files() {
                    self.add(files);
                }
            }
            "addFolder" => {
                if let Some(folder) = cx.dialog().set_title("Add every case in a folder").pick_folder() {
                    self.add(vec![folder]);
                }
            }
            "exportReport" => {
                let text = report::html(&self.bridge.session);
                self.save(cx, "margin-summary.html", ("Web page", "html"), text);
            }
            "exportCsv" => {
                let text = report::csv(&self.bridge.session);
                self.save(cx, "margin-summary.csv", ("CSV", "csv"), text);
            }
            "open" => {
                if let Some(id) = message.get("id").and_then(Value::as_u64) {
                    self.open(id);
                }
            }
            _ => self.bridge.handle(message),
        }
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
        protocol: "margins",
        global: "margins",
        title: "GS Engineering Toolbench - Margin Summary",
        name: "Margin Summary",
        size: (1280.0, 800.0),
        min_size: (860.0, 560.0),
        selftest_limit: Duration::from_secs(180),
        poll: Some(Duration::from_millis(200)),
        palette: true,
        assets: super::ui::asset,
        data_dir: crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("margin-summary").join("webview"),
    };
    window::run(spec, launch, |launch, _| {
        let mut session = Session::default();
        let scratch = if launch.selftest.is_some() {
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            super::write_samples(dir.path())?;
            session.add_folder(dir.path());
            Some(dir)
        } else {
            // The dashboard names no target; a file or folder given on the command line is listed.
            if let Some(target) = launch.target.as_ref().filter(|t| t.is_dir()) {
                session.add_folder(target);
            } else if let Some(target) = &launch.target {
                session.add_file(target);
            }
            None
        };
        Ok(Margins { bridge: Bridge::new(session), scratch })
    })
}
