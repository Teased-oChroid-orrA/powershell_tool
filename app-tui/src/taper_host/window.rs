//! The window: a `winit` window with a web view filling it. The solver runs on its own thread; file dialogs and
//! everything else about the machine are answered here.

use super::*;
use std::borrow::Cow;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

const SELFTEST_LIMIT: Duration = Duration::from_secs(240);

enum Message {
    /// Text posted by the page.
    Page(String),
    /// A finished solver reply.
    Reply(u64, String),
}

struct App {
    launch: Launch,
    store: Store,
    beside: PathBuf,
    active: String,
    problem: Option<String>,
    proxy: EventLoopProxy<Message>,
    solver: mpsc::Sender<(u64, Value)>,
    context: WebContext,
    // The web view must be dropped before its window.
    view: Option<WebView>,
    window: Option<Window>,
    deadline: Option<Instant>,
    outcome: Result<(), String>,
}

fn solver(proxy: EventLoopProxy<Message>) -> mpsc::Sender<(u64, Value)> {
    let (send, receive) = mpsc::channel::<(u64, Value)>();
    std::thread::spawn(move || {
        let mut session = taper_surface::api::Session::default();
        while let Ok((id, request)) = receive.recv() {
            let text = request.to_string();
            let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session.handle(&text))).unwrap_or_else(|_| {
                session = Default::default();
                json!({"ok": false, "error": "The solver failed on this input. Please keep the project file and report it."}).to_string()
            });
            if proxy.send_event(Message::Reply(id, reply)).is_err() {
                break;
            }
        }
    });
    send
}

/// The only addresses the window may load: the built-in pages (Windows spells the protocol as a host name).
fn ours(url: &str) -> bool {
    ["taper://localhost", "http://taper.localhost", "https://taper.localhost"].iter().any(|p| url.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (status, kind, body) = match taper_surface::ui::asset(request.uri().path()) {
        Some((kind, body)) => (200, kind, body),
        None => (404, "text/plain", &b"not found"[..]),
    };
    let mut response = Response::new(Cow::Borrowed(body));
    *response.status_mut() = wry::http::StatusCode::from_u16(status).unwrap_or_default();
    response.headers_mut().insert(header::CONTENT_TYPE, wry::http::HeaderValue::from_static(kind));
    response
}

impl App {
    fn open_view(&mut self, window: &Window) -> Result<WebView, String> {
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_custom_protocol("taper".into(), |_, request| serve(&request))
            .with_url("taper://localhost/index.html")
            .with_ipc_handler(move |request: Request<String>| {
                if ours(&request.uri().to_string()) {
                    let _ = proxy.send_event(Message::Page(request.into_body()));
                }
            })
            .with_navigation_handler(|url| ours(&url))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_background_color((20, 16, 12, 255))
            .with_clipboard(true)
            .with_hotkeys_zoom(true)
            .with_focused(true);
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            // No background traffic, and no host name resolves: the window cannot reach a network.
            builder
                .with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --no-pings --host-resolver-rules=\"MAP * ~NOTFOUND\"")
                .with_browser_accelerator_keys(false)
        };
        builder.build(window).map_err(|e| e.to_string())
    }

    /// The window could not start: say why, and on Windows offer to choose a runtime folder.
    fn no_view(&mut self, why: String) {
        if self.launch.selftest.is_some() {
            return self.finish(false, &[format!("the web view did not start ({}): {why}", self.active)]);
        }
        let hint = if cfg!(windows) { "\n\nThis window needs the WebView2 runtime. Choose the folder of a Fixed Version runtime now?" } else { "" };
        let buttons = if cfg!(windows) { rfd::MessageButtons::YesNo } else { rfd::MessageButtons::Ok };
        let answer = rfd::MessageDialog::new().set_title("Taper Surface").set_description(format!("The window could not start.\n\nRuntime: {}\n{why}{hint}", self.active)).set_buttons(buttons).show();
        if cfg!(windows) && answer == rfd::MessageDialogResult::Yes {
            self.outcome = match self.pick_runtime() {
                Ok(true) => {
                    rfd::MessageDialog::new().set_title("Taper Surface").set_description("Saved. Open Taper Surface again.").show();
                    Ok(())
                }
                Ok(false) => Err(why),
                Err(e) => {
                    rfd::MessageDialog::new().set_title("Taper Surface").set_description(&e).show();
                    Err(e)
                }
            };
        } else {
            self.outcome = Err(why);
        }
    }

    /// `Ok(false)`: the user closed the picker.
    fn pick_runtime(&mut self) -> Result<bool, String> {
        let Some(folder) = self.dialog().set_title("Folder of the WebView2 Fixed Version runtime").pick_folder() else { return Ok(false) };
        runtime_folder(&folder)?;
        let mut options = self.store.options();
        options.webview_folder = Some(folder);
        self.store.save_options(&options)?;
        Ok(true)
    }

    fn dialog(&self) -> rfd::FileDialog {
        match &self.window {
            Some(w) => rfd::FileDialog::new().set_parent(w),
            None => rfd::FileDialog::new(),
        }
    }

    fn report(&self) -> Value {
        self.store.runtime_report(&self.active, self.problem.as_deref(), &self.beside)
    }

    /// Requests about this machine.
    fn host(&mut self, op: &str, request: &Value) -> Result<Value, String> {
        let text = |name: &str| request.get(name).and_then(Value::as_str);
        let project = text("kind") != Some("csv");
        Ok(match op {
            "host.open" => match self.dialog().add_filter("Taper Surface project", &["json"]).add_filter("All files", &["*"]).pick_file() {
                Some(file) => json!({"text": read_text(&file)?, "path": file.to_string_lossy()}),
                None => json!({"cancelled": true}),
            },
            "host.save" => {
                let body = text("text").ok_or("Nothing to save.")?;
                let file = match text("path") {
                    Some(p) => Some(PathBuf::from(p)),
                    None => {
                        let (label, ext) = if project { ("Taper Surface project", "json") } else { ("CSV", "csv") };
                        self.dialog().add_filter(label, &[ext]).set_file_name(text("name").unwrap_or("surface")).save_file()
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
                if self.launch.selftest.is_none() {
                    self.store.autosave(text("text").ok_or("Nothing to save.")?, text("path"))?;
                }
                json!({})
            }
            "host.restore" => {
                if self.launch.selftest.is_some() {
                    json!({"text": null, "path": null, "selftest": true})
                } else {
                    self.store.restore(self.launch.file.as_deref())
                }
            }
            "host.options" => self.report(),
            "host.pickFolder" => {
                let saved = self.pick_runtime()?;
                let mut r = self.report();
                if saved {
                    r["said"] = json!("Saved. It is used the next time this window opens.");
                }
                r
            }
            "host.setFolder" => {
                let mut options = self.store.options();
                options.webview_folder = text("folder").map(PathBuf::from);
                self.store.save_options(&options)?;
                self.report()
            }
            "host.grant" => {
                let options = self.store.options();
                let (Runtime::Folder(folder), _) = choose_runtime(options.webview_folder.as_deref(), &self.beside) else {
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
                let mut r = self.report();
                r["said"] = json!("Access granted.");
                r
            }
            other => return Err(format!("Unknown request {other}.")),
        })
    }

    fn reply(&self, id: u64, json: &str) {
        if let Some(view) = &self.view {
            if let Err(e) = view.evaluate_script(&format!("window.__taper&&window.__taper.reply({id},{json})")) {
                eprintln!("taper surface: reply {id} was not delivered: {e}");
            }
        }
    }

    fn page(&mut self, body: &str) {
        let Ok(message) = serde_json::from_str::<Value>(body) else { return };
        let (Some(id), Some(request)) = (message.get("id").and_then(Value::as_u64), message.get("request")) else { return };
        let op = request.get("op").and_then(Value::as_str).unwrap_or_default().to_string();
        if op == "host.selftest" {
            if self.launch.selftest.is_some() {
                let mut lines: Vec<String> = request.get("lines").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
                lines.push(format!("runtime: {}", self.active));
                if let Some(w) = &self.window {
                    let size = w.inner_size().to_logical::<f64>(w.scale_factor());
                    lines.push(format!("window: {:.0} x {:.0}", size.width, size.height));
                }
                self.finish(request.get("ok").and_then(Value::as_bool) == Some(true), &lines);
            }
            return;
        }
        if op.starts_with("host.") {
            let reply = match self.host(&op, request) {
                Ok(Value::Object(mut m)) => {
                    m.insert("ok".into(), Value::Bool(true));
                    Value::Object(m)
                }
                Ok(_) => json!({"ok": true}),
                Err(e) => json!({"ok": false, "error": e}),
            };
            self.reply(id, &reply.to_string());
        } else if self.solver.send((id, request.clone())).is_err() {
            self.reply(id, &json!({"ok": false, "error": "The solver has stopped. Reopen the window."}).to_string());
        }
    }

    /// End a self test.
    fn finish(&mut self, ok: bool, lines: &[String]) {
        let report = format!("{}\n{}\n", lines.join("\n"), if ok { "SELFTEST PASSED" } else { "SELFTEST FAILED" });
        print!("{report}");
        if let Some(Some(file)) = &self.launch.selftest {
            if let Err(e) = std::fs::write(file, &report) {
                eprintln!("taper surface: the report could not be written: {e}");
            }
        }
        self.outcome = if ok { Ok(()) } else { Err("the self test failed".into()) };
        self.launch.selftest = None;
        self.deadline = Some(Instant::now());
    }
}

impl ApplicationHandler<Message> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes().with_title("GS Engineering Toolbench - Taper Surface").with_inner_size(LogicalSize::new(1440.0, 900.0)).with_min_inner_size(LogicalSize::new(1000.0, 640.0));
        let window = match event_loop.create_window(attributes) {
            Ok(w) => w,
            Err(e) => {
                self.outcome = Err(e.to_string());
                return event_loop.exit();
            }
        };
        match self.open_view(&window) {
            Ok(view) => {
                self.view = Some(view);
                self.window = Some(window);
                if self.launch.selftest.is_some() {
                    self.deadline = Some(Instant::now() + SELFTEST_LIMIT);
                }
            }
            Err(why) => {
                self.window = Some(window);
                self.no_view(why);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Message) {
        match event {
            Message::Page(body) => self.page(&body),
            Message::Reply(id, json) => self.reply(id, &json),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            // The page autosaves shortly after every change, so nothing is held back here.
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(true) => {
                if let Some(view) = &self.view {
                    let _ = view.focus();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(deadline) = self.deadline else { return };
        if Instant::now() < deadline {
            return event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
        }
        if self.launch.selftest.is_some() {
            self.finish(false, &[format!("no result from the page within {} s", SELFTEST_LIMIT.as_secs())]);
        }
        event_loop.exit();
    }
}

pub(super) fn run(launch: Launch) -> Result<(), String> {
    let store = Store::new(Store::default_dir());
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default();
    let (active, problem) = if cfg!(windows) {
        let (runtime, problem) = choose_runtime(store.options().webview_folder.as_deref(), &beside);
        match runtime {
            Runtime::Folder(folder) => {
                // Read by the WebView2 loader. Set before any other thread exists.
                std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &folder);
                (folder.to_string_lossy().into_owned(), problem)
            }
            Runtime::Installed => {
                std::env::remove_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER");
                ("the WebView2 runtime installed in Windows".to_string(), problem)
            }
        }
    } else {
        ("the system web view".to_string(), None)
    };
    let event_loop = EventLoop::<Message>::with_user_event().build().map_err(|e| e.to_string())?;
    let proxy = event_loop.create_proxy();
    let context = WebContext::new(Some(store.dir.join("webview")));
    let mut app = App { launch, store, beside, active, problem, solver: solver(proxy.clone()), proxy, context, view: None, window: None, deadline: None, outcome: Ok(()) };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.view = None;
    app.outcome
}
