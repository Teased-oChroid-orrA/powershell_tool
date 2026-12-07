//! The window: a `winit` window with a web view filling it. The `SearchSession` lives here, on the main thread (it is
//! not `Send`, like in the egui window); a 100 ms timer polls it, which is what keeps the live per-file progress of a
//! run moving, and every change is pushed to the page as a message (`Bridge::tick`).

use super::bridge::Bridge;
use super::Launch;
use crate::gpu_viewer::editor::search::SearchSession;
use crate::gpu_viewer::gui::theme;
use crate::taper_host::{choose_runtime, Runtime, Store};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

const SELFTEST_LIMIT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(100);
const TITLE: &str = "GS Engineering Toolbench - Search";

enum Message {
    /// Text posted by the page.
    Page(String),
}

struct App {
    launch: Launch,
    active: String,
    proxy: EventLoopProxy<Message>,
    context: WebContext,
    bridge: Bridge,
    /// The palette last sent, to resend it when the circadian theme drifts or the person picks a theme.
    palette: Option<Value>,
    // The web view must be dropped before its window.
    view: Option<WebView>,
    window: Option<Window>,
    deadline: Option<Instant>,
    next_poll: Instant,
    outcome: Result<(), String>,
    /// Kept so the self test's folder is deleted when the window closes.
    _scratch: Option<tempfile::TempDir>,
}

/// The only addresses the window may load: the built-in pages (Windows spells the protocol as a host name).
fn ours(url: &str) -> bool {
    ["search://localhost", "http://search.localhost", "https://search.localhost"].iter().any(|p| url.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (status, kind, body) = match super::ui::asset(request.uri().path()) {
        Some((kind, body)) => (200, kind, body),
        None => (404, "text/plain", &b"not found"[..]),
    };
    let mut response = Response::new(Cow::Borrowed(body));
    *response.status_mut() = wry::http::StatusCode::from_u16(status).unwrap_or_default();
    response.headers_mut().insert(header::CONTENT_TYPE, wry::http::HeaderValue::from_static(kind));
    response
}

fn hex(c: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// The app's palette as the page's base colours; the page derives the rest.
fn palette_message(dark: bool) -> Value {
    let p = theme::palette(dark);
    json!({"t": "pal", "dark": p.dark, "bg": hex(p.bg), "panel": hex(p.panel), "raised": hex(p.raised), "line": hex(p.line), "side": hex(p.side), "text": hex(p.text), "dim": hex(p.dim), "muted": hex(p.muted),
        "accent": hex(p.accent), "link": hex(p.link), "select": hex(p.select), "onAccent": hex(p.on_accent), "good": hex(p.good), "warn": hex(p.warn), "bad": hex(p.bad)})
}

impl App {
    fn open_view(&mut self, window: &Window) -> Result<WebView, String> {
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_custom_protocol("search".into(), |_, request| serve(&request))
            .with_url("search://localhost/index.html")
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

    /// The window could not start: say why.
    fn no_view(&mut self, why: String) {
        if self.launch.selftest.is_some() {
            return self.finish(false, &[format!("the web view did not start ({}): {why}", self.active)]);
        }
        let hint = if cfg!(windows) { "\n\nThis window needs the WebView2 runtime; choose a Fixed Version folder in the Taper Surface window's Options." } else { "" };
        rfd::MessageDialog::new().set_title("Search").set_description(format!("The window could not start.\n\nRuntime: {}\n{why}{hint}", self.active)).show();
        self.outcome = Err(why);
    }

    fn send(&self, messages: &[Value]) {
        let Some(view) = &self.view else { return };
        for m in messages {
            if let Err(e) = view.evaluate_script(&format!("window.__search&&window.__search.recv({m})")) {
                eprintln!("search window: a message was not delivered: {e}");
            }
        }
    }

    /// Poll the session and push what changed (and the palette when it did).
    fn tick(&mut self) {
        let dark = self.bridge.dark.unwrap_or_else(|| !theme::is_day(theme::warmth()));
        let mut out = Vec::new();
        let pal = palette_message(dark);
        if self.palette.as_ref() != Some(&pal) {
            self.palette = Some(pal.clone());
            out.push(pal);
        }
        out.extend(self.bridge.tick());
        self.send(&out);
    }

    fn page(&mut self, body: &str) {
        let Ok(message) = serde_json::from_str::<Value>(body) else { return };
        match message.get("op").and_then(Value::as_str) {
            Some("selftest") => {
                if self.launch.selftest.is_some() {
                    let mut lines: Vec<String> = message.get("lines").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
                    lines.push(format!("runtime: {}", self.active));
                    if let Some(w) = &self.window {
                        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
                        lines.push(format!("window: {:.0} x {:.0}", size.width, size.height));
                    }
                    self.finish(message.get("ok").and_then(Value::as_bool) == Some(true), &lines);
                }
                return;
            }
            Some("ready") => {
                self.palette = None;
                let selftest = self.launch.selftest.is_some();
                self.bridge.handle(&message);
                self.send(&[self.bridge.init_message(selftest)]);
            }
            _ => self.bridge.handle(&message),
        }
        // A click shows at once, without waiting for the timer.
        self.tick();
    }

    /// End a self test.
    fn finish(&mut self, ok: bool, lines: &[String]) {
        let report = format!("{}\n{}\n", lines.join("\n"), if ok { "SELFTEST PASSED" } else { "SELFTEST FAILED" });
        print!("{report}");
        if let Some(Some(file)) = &self.launch.selftest {
            if let Err(e) = std::fs::write(file, &report) {
                eprintln!("search window: the report could not be written: {e}");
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
        let attributes = Window::default_attributes().with_title(TITLE).with_inner_size(LogicalSize::new(1280.0, 800.0)).with_min_inner_size(LogicalSize::new(900.0, 600.0));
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
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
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
        if let Some(deadline) = self.deadline {
            if Instant::now() >= deadline {
                if self.launch.selftest.is_some() {
                    self.finish(false, &[format!("no result from the page within {} s", SELFTEST_LIMIT.as_secs())]);
                }
                return event_loop.exit();
            }
        }
        if self.view.is_some() && Instant::now() >= self.next_poll {
            self.next_poll = Instant::now() + POLL;
            self.tick();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_poll));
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
    let store = Store::new(Store::default_dir());
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default();
    let active = if cfg!(windows) {
        // The Fixed Version folder chosen for the Taper Surface window is used here too.
        let (runtime, _) = choose_runtime(store.options().webview_folder.as_deref(), &beside);
        match runtime {
            Runtime::Folder(folder) => {
                // Read by the WebView2 loader. Set before any other thread exists.
                std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &folder);
                folder.to_string_lossy().into_owned()
            }
            Runtime::Installed => {
                std::env::remove_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER");
                "the WebView2 runtime installed in Windows".to_string()
            }
        }
    } else {
        "the system web view".to_string()
    };
    // The search and index stages are logged like the terminal toolbox's (no paths or terms, see debug_log).
    crate::debug_log::init();
    let selftest = launch.selftest.is_some();
    let (session, scratch) = if launch.selftest.is_some() {
        // Every read pauses, so the run lasts long enough for a progress report to list a file in flight.
        search_core::orchestrator::set_read_pause_ms(700);
        let dir = selftest_folder()?;
        (SearchSession::open_scratch(dir.path())?, Some(dir))
    } else {
        (SearchSession::open(launch.folder.as_deref())?, None)
    };
    let event_loop = EventLoop::<Message>::with_user_event().build().map_err(|e| e.to_string())?;
    let proxy = event_loop.create_proxy();
    let data: PathBuf = crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("search-workbench").join("webview");
    let context = WebContext::new(Some(data));
    let mut app = App { launch, active, proxy, context, bridge: if selftest { Bridge::new(session) } else { Bridge::new(session).with_stored_layout() }, palette: None, view: None, window: None, deadline: None, next_poll: Instant::now(), outcome: Ok(()), _scratch: scratch };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.view = None;
    app.outcome
}
