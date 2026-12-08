//! The Taper Surface workbench inside the shared window (`html_kit::window`): the solver runs on its own thread; file
//! dialogs and everything else about the machine are answered here.

use super::*;
use crate::html_kit::runtime::{choose_runtime, grant_arguments, Runtime};
use crate::html_kit::window::{self, Cx, Event, Spec, Workbench};
use std::sync::mpsc;
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

struct Taper {
    store: Store,
    /// The project file the window was started on.
    file: Option<PathBuf>,
    solver: mpsc::Sender<(u64, Value)>,
}

fn solver(proxy: EventLoopProxy<Event>) -> mpsc::Sender<(u64, Value)> {
    let (send, receive) = mpsc::channel::<(u64, Value)>();
    std::thread::spawn(move || {
        let mut session = taper_surface::api::Session::default();
        while let Ok((id, request)) = receive.recv() {
            let text = request.to_string();
            let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session.handle(&text))).unwrap_or_else(|_| {
                session = Default::default();
                json!({"ok": false, "error": "The solver failed on this input. Please keep the project file and report it."}).to_string()
            });
            if proxy.send_event(Event::Reply(id, reply)).is_err() {
                break;
            }
        }
    });
    send
}

fn deliver(cx: &Cx, id: u64, json: &str) {
    cx.eval(&format!("window.__taper&&window.__taper.reply({id},{json})"));
}

impl Taper {
    /// Requests about this machine.
    fn host(&mut self, cx: &Cx, op: &str, request: &Value) -> Result<Value, String> {
        let text = |name: &str| request.get(name).and_then(Value::as_str);
        let project = text("kind") != Some("csv");
        Ok(match op {
            "host.open" => match cx.dialog().add_filter("Taper Surface project", &["json"]).add_filter("All files", &["*"]).pick_file() {
                Some(file) => json!({"text": read_text(&file)?, "path": file.to_string_lossy()}),
                None => json!({"cancelled": true}),
            },
            "host.save" => {
                let body = text("text").ok_or("Nothing to save.")?;
                let file = match text("path") {
                    Some(p) => Some(PathBuf::from(p)),
                    None => {
                        let (label, ext) = if project { ("Taper Surface project", "json") } else { ("CSV", "csv") };
                        cx.dialog().add_filter(label, &[ext]).set_file_name(text("name").unwrap_or("surface")).save_file()
                    }
                };
                match file {
                    Some(file) => {
                        write_text(&file, body, project)?;
                        json!({"path": file.to_string_lossy()})
                    }
                    None => json!({"cancelled": true}),
                }
            }
            "host.autosave" => {
                if !cx.selftest {
                    self.store.autosave(text("text").ok_or("Nothing to save.")?, text("path"))?;
                }
                json!({})
            }
            "host.restore" => {
                if cx.selftest {
                    json!({"text": null, "path": null, "selftest": true})
                } else {
                    self.store.restore(self.file.as_deref())
                }
            }
            "host.options" => cx.runtime_report(),
            "host.pickFolder" => {
                let saved = cx.pick_runtime()?;
                let mut r = cx.runtime_report();
                if saved {
                    r["said"] = json!("Saved. It is used the next time this window opens.");
                }
                r
            }
            "host.setFolder" => {
                let mut options = cx.prefs().options();
                options.webview_folder = text("folder").map(PathBuf::from);
                cx.prefs().save_options(&options)?;
                cx.runtime_report()
            }
            "host.grant" => {
                let options = cx.prefs().options();
                let (Runtime::Folder(folder), _) = choose_runtime(options.webview_folder.as_deref(), cx.beside()) else {
                    return Err("There is no Fixed Version folder to change.".into());
                };
                if !cfg!(windows) {
                    return Err("This only applies to Windows.".into());
                }
                for arguments in grant_arguments(&folder) {
                    let done = crate::console::without_console_window(&mut std::process::Command::new("icacls")).args(&arguments).output().map_err(|e| format!("icacls could not start: {e}"))?;
                    if !done.status.success() {
                        return Err(format!("icacls failed: {}", String::from_utf8_lossy(&done.stderr).trim()));
                    }
                }
                let mut r = cx.runtime_report();
                r["said"] = json!("Access granted.");
                r
            }
            other => return Err(format!("Unknown request {other}.")),
        })
    }
}

impl Workbench for Taper {
    fn page(&mut self, cx: &mut Cx, message: &Value) {
        let (Some(id), Some(request)) = (message.get("id").and_then(Value::as_u64), message.get("request")) else { return };
        let op = request.get("op").and_then(Value::as_str).unwrap_or_default().to_string();
        if op.starts_with("host.") {
            let reply = match self.host(cx, &op, request) {
                Ok(Value::Object(mut m)) => {
                    m.insert("ok".into(), Value::Bool(true));
                    Value::Object(m)
                }
                Ok(_) => json!({"ok": true}),
                Err(e) => json!({"ok": false, "error": e}),
            };
            deliver(cx, id, &reply.to_string());
        } else if self.solver.send((id, request.clone())).is_err() {
            deliver(cx, id, &json!({"ok": false, "error": "The solver has stopped. Reopen the window."}).to_string());
        }
    }

    fn reply(&mut self, cx: &mut Cx, id: u64, json: &str) {
        deliver(cx, id, json);
    }
}

pub(super) fn run(launch: Launch) -> Result<(), String> {
    let dir = Store::default_dir();
    let spec = Spec {
        protocol: "taper",
        global: "taper",
        title: "GS Engineering Toolbench - Taper Surface",
        name: "Taper Surface",
        size: (1440.0, 900.0),
        min_size: (1000.0, 640.0),
        selftest_limit: Duration::from_secs(240),
        poll: None,
        palette: false,
        assets: asset,
        data_dir: dir.join("webview"),
    };
    window::run(spec, launch, move |launch, proxy| Ok(Taper { store: Store::new(dir), file: launch.target.clone(), solver: solver(proxy.clone()) }))
}
