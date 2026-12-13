//! The window every HTML workbench shares: a `winit` window with a web view filling it, the private page protocol, the
//! navigation lock, the palette push, an optional poll timer, the web view runtime choice and the `--selftest` driver.
//! A workbench supplies only a [`Spec`] (names, sizes, assets) and a [`Workbench`] (what a page message means).
//!
//! The web view is not `Send` and the workbench lives on the window's main thread with it. Slow work belongs on a
//! thread of the workbench's own that answers through the [`EventLoopProxy`] (`Event::Reply`, see `taper_host`).

use super::assets::Asset;
use super::launch::Launch;
use super::runtime::{self, Prefs};
use crate::gpu_viewer::gui::theme;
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
use std::io::Write as _;
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

#[cfg(target_os = "macos")]
use super::macos;

/// What differs between workbench windows.
pub struct Spec {
    /// The page protocol: pages load from `<protocol>://localhost/index.html` (Windows spells it `http://<protocol>.localhost`).
    pub protocol: &'static str,
    /// The page's global (`window.__<global>`): the program calls `.recv(message)` on it.
    pub global: &'static str,
    /// The window title, and the short name in dialogs and logs.
    pub title: &'static str,
    pub name: &'static str,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
    /// How long a self test may take before it counts as failed.
    pub selftest_limit: Duration,
    /// `Some`: call [`Workbench::tick`] this often (live progress). `None`: the page asks, the program answers.
    pub poll: Option<Duration>,
    /// Push the app's palette (`pal`) to the page and again when it changes.
    pub palette: bool,
    /// The page's files (`ui::asset` of the host).
    pub assets: fn(&str) -> Option<Asset>,
    /// Where the web view keeps its own data.
    pub data_dir: PathBuf,
}

/// What the event loop delivers to the main thread.
pub enum Event {
    /// Text posted by the page.
    Page(String),
    /// A background job's answer (`id`, JSON text), sent through the proxy.
    Reply(u64, String),
}

/// What a workbench is. Everything runs on the window's main thread.
pub trait Workbench {
    /// The page said `ready` (first load or a reload): reset what it must be sent again, and answer with the messages
    /// that start it (`init`). `selftest` is true under `--selftest`.
    fn ready(&mut self, _message: &Value, _selftest: bool) -> Vec<Value> {
        Vec::new()
    }
    /// Any other message the page posted (the self test result and `ready` are the kit's).
    fn page(&mut self, cx: &mut Cx, message: &Value);
    /// The poll timer, and right after every page message (a click shows at once): what changed, as messages.
    fn tick(&mut self) -> Vec<Value> {
        Vec::new()
    }
    /// The theme the person picked in the page; `None`: follow the time of day.
    fn dark(&self) -> Option<bool> {
        None
    }
    /// A background job finished (`Event::Reply`).
    fn reply(&mut self, _cx: &mut Cx, _id: u64, _json: &str) {}
}

/// What a workbench may do to the machine and the page while it handles a message.
pub struct Cx<'a> {
    view: &'a Option<WebView>,
    window: &'a Option<Window>,
    spec: &'a Spec,
    prefs: &'a Prefs,
    beside: &'a Path,
    /// The web view runtime in use, and what is wrong with the one chosen (if anything).
    pub active: &'a str,
    pub problem: Option<&'a str>,
    /// True under `--selftest`.
    pub selftest: bool,
}

impl Cx<'_> {
    /// Run a script in the page.
    pub fn eval(&self, script: &str) {
        if let Some(view) = self.view {
            if let Err(e) = view.evaluate_script(script) {
                eprintln!("{}: a message was not delivered: {e}", self.spec.name);
            }
        }
    }
    /// Send messages to the page's `recv`.
    pub fn send(&self, messages: &[Value]) {
        send(self.view, self.spec, messages);
    }
    /// A file dialog that belongs to the window.
    pub fn dialog(&self) -> rfd::FileDialog {
        match self.window {
            Some(w) => rfd::FileDialog::new().set_parent(w),
            None => rfd::FileDialog::new(),
        }
    }
    pub fn prefs(&self) -> &Prefs {
        self.prefs
    }
    pub fn beside(&self) -> &Path {
        self.beside
    }
    /// The Options dialog's view of the runtime.
    pub fn runtime_report(&self) -> Value {
        self.prefs.runtime_report(self.active, self.problem, self.beside)
    }
    /// Let the person choose a Fixed Version runtime folder and remember it. `Ok(false)`: they closed the picker.
    pub fn pick_runtime(&self) -> Result<bool, String> {
        pick_runtime(&self.dialog(), self.prefs)
    }
}

fn pick_runtime(dialog: &rfd::FileDialog, prefs: &Prefs) -> Result<bool, String> {
    let Some(folder) = dialog.clone().set_title("Folder of the WebView2 Fixed Version runtime").pick_folder() else { return Ok(false) };
    runtime::runtime_folder(&folder)?;
    let mut options = prefs.options();
    options.webview_folder = Some(folder);
    prefs.save_options(&options)?;
    Ok(true)
}

fn send(view: &Option<WebView>, spec: &Spec, messages: &[Value]) {
    let Some(view) = view else { return };
    let g = spec.global;
    for m in messages {
        if let Err(e) = view.evaluate_script(&format!("window.__{g}&&window.__{g}.recv({m})")) {
            eprintln!("{}: a message was not delivered: {e}", spec.name);
        }
    }
}

/// The only addresses a window may load: its built-in pages (Windows spells the protocol as a host name).
fn ours(protocol: &str, url: &str) -> bool {
    [format!("{protocol}://localhost"), format!("http://{protocol}.localhost"), format!("https://{protocol}.localhost")].iter().any(|p| url.strip_prefix(p.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

fn serve(assets: fn(&str) -> Option<Asset>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (status, kind, body) = match assets(request.uri().path()) {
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

/// The app's palette as the page's base colours (`kit.palette` in `kit.js` sets them); the page derives the rest.
pub fn palette_message(dark: bool) -> Value {
    let p = theme::palette(dark);
    json!({"t": "pal", "dark": p.dark, "bg": hex(p.bg), "panel": hex(p.panel), "raised": hex(p.raised), "line": hex(p.line), "side": hex(p.side), "text": hex(p.text), "dim": hex(p.dim), "muted": hex(p.muted),
        "accent": hex(p.accent), "link": hex(p.link), "select": hex(p.select), "onAccent": hex(p.on_accent), "good": hex(p.good), "warn": hex(p.warn), "bad": hex(p.bad)})
}

struct App<W: Workbench> {
    spec: Spec,
    launch: Launch,
    prefs: Prefs,
    beside: PathBuf,
    active: String,
    problem: Option<String>,
    proxy: EventLoopProxy<Event>,
    context: WebContext,
    wb: W,
    /// The palette last sent, to resend it when the circadian theme drifts or the person picks a theme.
    palette: Option<Value>,
    // The web view must be dropped before its window.
    view: Option<WebView>,
    window: Option<Window>,
    deadline: Option<Instant>,
    next_poll: Instant,
    outcome: Result<(), String>,
}

impl<W: Workbench> App<W> {
    fn open_view(&mut self, window: &Window) -> Result<WebView, String> {
        let proxy = self.proxy.clone();
        let (protocol, assets) = (self.spec.protocol, self.spec.assets);
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_custom_protocol(protocol.into(), move |_, request| serve(assets, &request))
            .with_url(format!("{protocol}://localhost/index.html"))
            .with_ipc_handler(move |request: Request<String>| {
                if ours(protocol, &request.uri().to_string()) {
                    let _ = proxy.send_event(Event::Page(request.into_body()));
                }
            })
            .with_navigation_handler(move |url| ours(protocol, &url))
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
        #[cfg(target_os = "macos")]
        let view = macos::build(builder, window);
        #[cfg(not(target_os = "macos"))]
        let view = builder.build(window);
        view.map_err(|e| e.to_string())
    }

    /// The window could not start: say why, and on Windows offer to choose a runtime folder.
    fn no_view(&mut self, why: String) {
        let name = self.spec.name;
        if self.launch.selftest.is_some() {
            return self.finish(false, &[format!("the web view did not start ({}): {why}", self.active)]);
        }
        let hint = if cfg!(windows) { "\n\nThis window needs the WebView2 runtime. Choose the folder of a Fixed Version runtime now?" } else { "" };
        let buttons = if cfg!(windows) { rfd::MessageButtons::YesNo } else { rfd::MessageButtons::Ok };
        let problem = self.problem.as_ref().map(|p| format!("\n{p}")).unwrap_or_default();
        let answer = rfd::MessageDialog::new().set_title(name).set_description(format!("The window could not start.\n\nRuntime: {}\n{why}{problem}{hint}", self.active)).set_buttons(buttons).show();
        if cfg!(windows) && answer == rfd::MessageDialogResult::Yes {
            let dialog = match &self.window {
                Some(w) => rfd::FileDialog::new().set_parent(w),
                None => rfd::FileDialog::new(),
            };
            self.outcome = match pick_runtime(&dialog, &self.prefs) {
                Ok(true) => {
                    rfd::MessageDialog::new().set_title(name).set_description(format!("Saved. Open {name} again.")).show();
                    Ok(())
                }
                Ok(false) => Err(why),
                Err(e) => {
                    rfd::MessageDialog::new().set_title(name).set_description(&e).show();
                    Err(e)
                }
            };
        } else {
            self.outcome = Err(why);
        }
    }

    /// Ask the workbench for what changed and push it (and the palette when it did).
    fn tick(&mut self) {
        let mut out = Vec::new();
        if self.spec.palette {
            let pal = palette_message(self.wb.dark().unwrap_or_else(|| !theme::is_day(theme::warmth())));
            if self.palette.as_ref() != Some(&pal) {
                self.palette = Some(pal.clone());
                out.push(pal);
            }
        }
        out.extend(self.wb.tick());
        send(&self.view, &self.spec, &out);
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
                let out = self.wb.ready(&message, self.launch.selftest.is_some());
                send(&self.view, &self.spec, &out);
            }
            _ => {
                let mut cx = Cx { view: &self.view, window: &self.window, spec: &self.spec, prefs: &self.prefs, beside: &self.beside, active: &self.active, problem: self.problem.as_deref(), selftest: self.launch.selftest.is_some() };
                self.wb.page(&mut cx, &message);
            }
        }
        // A click shows at once, without waiting for the timer.
        self.tick();
    }

    /// End a self test.
    fn finish(&mut self, ok: bool, lines: &[String]) {
        #[cfg(target_os = "macos")]
        if let Some(window) = &self.window {
            macos::resign_key(window);
        }
        let report = format!("{}\n{}\n", lines.join("\n"), if ok { "SELFTEST PASSED" } else { "SELFTEST FAILED" });
        // The file first: it is what a script reads, and `print!` panics when standard output cannot be written.
        if let Some(Some(file)) = &self.launch.selftest {
            if let Err(e) = std::fs::write(file, &report) {
                eprintln!("{}: the report could not be written: {e}", self.spec.name);
            }
        }
        let _ = std::io::stdout().write_all(report.as_bytes());
        self.outcome = if ok { Ok(()) } else { Err("the self test failed".into()) };
        self.launch.selftest = None;
        self.deadline = Some(Instant::now());
    }
}

impl<W: Workbench> ApplicationHandler<Event> for App<W> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (w, h) = self.spec.size;
        let (mw, mh) = self.spec.min_size;
        let attributes = Window::default_attributes().with_title(self.spec.title).with_inner_size(LogicalSize::new(w, h)).with_min_inner_size(LogicalSize::new(mw, mh));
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
                    self.deadline = Some(Instant::now() + self.spec.selftest_limit);
                }
            }
            Err(why) => {
                self.window = Some(window);
                self.no_view(why);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: Event) {
        match event {
            Event::Page(body) => self.page(&body),
            Event::Reply(id, json) => {
                let mut cx = Cx { view: &self.view, window: &self.window, spec: &self.spec, prefs: &self.prefs, beside: &self.beside, active: &self.active, problem: self.problem.as_deref(), selftest: self.launch.selftest.is_some() };
                self.wb.reply(&mut cx, id, &json);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            // A page that keeps its work (Taper autosaves shortly after every change) holds nothing back here.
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
                    self.finish(false, &[format!("no result from the page within {} s", self.spec.selftest_limit.as_secs())]);
                }
                return event_loop.exit();
            }
        }
        let poll = self.spec.poll.map(|every| {
            if self.view.is_some() && Instant::now() >= self.next_poll {
                self.next_poll = Instant::now() + every;
                self.tick();
            }
            self.next_poll
        });
        match [poll, self.deadline].into_iter().flatten().min() {
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

/// Open the window and run it until it closes. `make` builds the workbench once the web view runtime is chosen; it gets
/// the launch and the proxy a background thread answers through. A failed self test is an `Err`.
pub fn run<W: Workbench>(spec: Spec, launch: Launch, make: impl FnOnce(&Launch, &EventLoopProxy<Event>) -> Result<W, String>) -> Result<(), String> {
    let prefs = Prefs::new(Prefs::default_dir());
    let beside = runtime::beside_program();
    let (active, problem) = runtime::activate(&prefs, &beside);
    let event_loop = EventLoop::<Event>::with_user_event().build().map_err(|e| e.to_string())?;
    let proxy = event_loop.create_proxy();
    let wb = make(&launch, &proxy)?;
    let context = WebContext::new(Some(spec.data_dir.clone()));
    let mut app = App { spec, launch, prefs, beside, active, problem, proxy, context, wb, palette: None, view: None, window: None, deadline: None, next_poll: Instant::now(), outcome: Ok(()) };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.view = None;
    app.outcome
}
