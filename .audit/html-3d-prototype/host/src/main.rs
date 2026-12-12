//! Measurement harness: a `wry` window that serves the prototype page and binary / JSON / base64 meshes over the same
//! kind of private protocol the HTML workbenches use, answers its pointer and pick messages, and writes the report.
//! `html3d-host <report.json> [extra WebView2 browser arguments]`
use base64::Engine as _;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};
use wry::http::{Request, Response};
use wry::{WebView, WebViewBuilder};

struct Mesh {
    nv: usize,
    nt: usize,
    frames: usize,
    fields: usize,
    pos: Vec<f32>,
    surf: Vec<f32>,
    idx: Vec<u32>,
    samples: Vec<f32>,
    field: Vec<f32>,
}

/// The same cube sphere as `app.js` `makeMesh`.
fn mesh(n: usize, frames: usize, fields: usize) -> Mesh {
    let nv = 6 * (n + 1) * (n + 1);
    let mut m = Mesh { nv, nt: 12 * n * n, frames, fields, pos: Vec::with_capacity(3 * nv), surf: Vec::with_capacity(nv), idx: Vec::new(), samples: Vec::new(), field: Vec::new() };
    for f in 0..6 {
        let base = (m.pos.len() / 3) as u32;
        for j in 0..=n {
            for i in 0..=n {
                let (a, b) = (2.0 * i as f64 / n as f64 - 1.0, 2.0 * j as f64 / n as f64 - 1.0);
                let (s, ax) = (if f % 2 == 1 { 1.0 } else { -1.0 }, f >> 1);
                let mut p = [0.0; 3];
                p[ax] = s;
                p[(ax + 1) % 3] = a * s;
                p[(ax + 2) % 3] = b;
                let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                m.pos.extend([(0.4 * p[0] / l) as f32, (0.25 * p[1] / l) as f32, (0.18 * p[2] / l) as f32]);
                m.surf.push(f as f32);
            }
        }
        let w = (n + 1) as u32;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let q = base + j * w + i;
                m.idx.extend([q, q + 1, q + w + 1, q, q + w + 1, q + w]);
            }
        }
    }
    for fr in 0..frames {
        let k = (std::f32::consts::TAU * fr as f32 / frames as f32).sin();
        for i in 0..nv {
            let x = m.pos[3 * i];
            m.samples.extend([0.0, k * x * x, 0.0, 0.5 + x]);
        }
    }
    for k in 0..fields {
        for i in 0..nv {
            m.field.push(m.pos[3 * i + k % 3]);
        }
    }
    m
}

fn push_f32(out: &mut Vec<u8>, v: &[f32]) {
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

fn binary(m: &Mesh) -> Vec<u8> {
    let mut head = json!({"nv": m.nv, "nt": m.nt, "frames": m.frames, "fields": m.fields}).to_string().into_bytes();
    while (4 + head.len()) % 4 != 0 {
        head.push(b' ');
    }
    let mut out = Vec::with_capacity(4 + head.len() + 4 * (m.pos.len() + m.surf.len() + m.idx.len() + m.samples.len() + m.field.len()));
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(head);
    push_f32(&mut out, &m.pos);
    push_f32(&mut out, &m.surf);
    for i in &m.idx {
        out.extend_from_slice(&i.to_le_bytes());
    }
    push_f32(&mut out, &m.samples);
    push_f32(&mut out, &m.field);
    out
}

fn encode(m: &Mesh, enc: &str) -> (Vec<u8>, &'static str) {
    match enc {
        "json" => (json!({"pos": m.pos, "surf": m.surf, "idx": m.idx, "samples": m.samples, "field": m.field}).to_string().into_bytes(), "application/json"),
        "b64" => (base64::engine::general_purpose::STANDARD.encode(binary(m)).into_bytes(), "text/plain"),
        _ => (binary(m), "application/octet-stream"),
    }
}

fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (path, query) = (request.uri().path(), request.uri().query().unwrap_or(""));
    let arg = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(a, _)| *a == k).map(|(_, v)| v);
    let num = |k: &str, d: usize| arg(k).and_then(|v| v.parse().ok()).unwrap_or(d).min(1000);
    let (body, mime): (Cow<'static, [u8]>, &str) = match path {
        "/index.html" => (Cow::Borrowed(include_bytes!("../../index.html")), "text/html"),
        "/app.js" => (Cow::Borrowed(include_bytes!("../../app.js")), "text/javascript"),
        "/scene" => {
            let (b, mime) = encode(&mesh(num("n", 8), num("frames", 1).max(1), num("fields", 0)), arg("enc").unwrap_or("bin"));
            (Cow::Owned(b), mime)
        }
        _ => return Response::builder().status(404).body(Cow::Borrowed(&b""[..])).expect("response"),
    };
    Response::builder().header("Content-Type", mime).header("Cache-Control", "no-store").body(body).expect("response")
}

/// Screen point to the surface under it, on the model-space triangles (brute force is too slow for 1M, so bin by screen).
struct Picker {
    m: Mesh,
    camera: Option<[f32; 5]>,
    bins: Vec<Vec<u32>>,
    projected: Vec<[f32; 3]>,
}
const BINS: usize = 64;
impl Picker {
    fn pick(&mut self, x: f32, y: f32, camera: [f32; 5]) -> i64 {
        let [yaw, pitch, zoom, w, h] = camera;
        if self.camera != Some(camera) {
            let (cy, sy, cp, sp) = (yaw.cos(), yaw.sin(), pitch.cos(), pitch.sin());
            let pos = &self.m.pos;
            self.projected = (0..self.m.nv)
                .map(|i| {
                    let p = [pos[3 * i], pos[3 * i + 1], pos[3 * i + 2]];
                    let q = [cy * p[0] + sy * p[2], p[1], -sy * p[0] + cy * p[2]];
                    let r = [q[0], cp * q[1] - sp * q[2], sp * q[1] + cp * q[2]];
                    [(r[0] * zoom / (w / h) + 1.0) * 0.5 * w, (1.0 - r[1] * zoom) * 0.5 * h, r[2]]
                })
                .collect();
            self.bins = vec![Vec::new(); BINS * BINS];
            let bin = |v: f32, size: f32| ((v / size * BINS as f32) as isize).clamp(0, BINS as isize - 1) as usize;
            for t in 0..self.m.nt {
                let c = [0, 1, 2].map(|e| self.projected[self.m.idx[3 * t + e] as usize]);
                let (x0, x1) = (c[0][0].min(c[1][0]).min(c[2][0]), c[0][0].max(c[1][0]).max(c[2][0]));
                let (y0, y1) = (c[0][1].min(c[1][1]).min(c[2][1]), c[0][1].max(c[1][1]).max(c[2][1]));
                for by in bin(y0, h)..=bin(y1, h) {
                    for bx in bin(x0, w)..=bin(x1, w) {
                        self.bins[by * BINS + bx].push(t as u32);
                    }
                }
            }
            self.camera = Some(camera);
        }
        let cell = |v: f32, size: f32| ((v / size * BINS as f32) as usize).min(BINS - 1);
        let mut best = (f32::INFINITY, -1i64);
        for &t in &self.bins[cell(y, h) * BINS + cell(x, w)] {
            let [a, b, c] = [0, 1, 2].map(|e| self.projected[self.m.idx[3 * t as usize + e] as usize]);
            let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            if det.abs() < 1e-12 {
                continue;
            }
            let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / det;
            let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / det;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                let depth = a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]);
                if depth < best.0 {
                    best = (depth, self.m.surf[self.m.idx[3 * t as usize] as usize] as i64);
                }
            }
        }
        best.1
    }
}

struct App {
    proxy: EventLoopProxy<String>,
    args: String,
    report_path: String,
    window: Option<Window>,
    view: Option<WebView>,
    picker: Option<Picker>,
    started: Instant,
    ok: bool,
}

impl App {
    fn reply(&self, id: &Value, data: &str) {
        if let Some(v) = &self.view {
            let _ = v.evaluate_script(&format!("window.__proto({id},{data})"));
        }
    }
    fn write(&self, report: &Value) {
        let mut report = report.clone();
        report["load"] = json!(std::process::Command::new("uptime").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()));
        if let Err(e) = std::fs::write(&self.report_path, serde_json::to_string_pretty(&report).unwrap_or_default()) {
            eprintln!("report: {e}");
        }
    }
}

impl ApplicationHandler<String> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = el.create_window(Window::default_attributes().with_title("html3d").with_inner_size(LogicalSize::new(1240, 720))).expect("window");
        let proxy = self.proxy.clone();
        let builder = WebViewBuilder::new()
            .with_custom_protocol("proto".into(), |_, request| serve(&request))
            .with_url("proto://localhost/index.html")
            .with_ipc_handler(move |r: Request<String>| {
                let _ = proxy.send_event(r.into_body());
            });
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder.with_additional_browser_args(format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection {}", self.args))
        };
        match builder.build(&window) {
            Ok(v) => self.view = Some(v),
            Err(e) => {
                eprintln!("no web view: {e}");
                el.exit();
            }
        }
        window.focus_window();
        self.window = Some(window);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, body: String) {
        let Ok(m) = serde_json::from_str::<Value>(&body) else { return };
        let id = m["id"].clone();
        let f = |k: &str| m[k].as_f64().unwrap_or(0.0) as f32;
        match m["op"].as_str() {
            Some("load") => {
                self.picker = Some(Picker { m: mesh(m["n"].as_u64().unwrap_or(8) as usize, 1, 0), camera: None, bins: Vec::new(), projected: Vec::new() });
                self.reply(&id, "true");
            }
            Some("pick") => {
                let s = self.picker.as_mut().map_or(-1, |p| p.pick(f("x"), f("y"), [f("yaw"), f("pitch"), f("zoom"), f("w"), f("h")]));
                self.reply(&id, &s.to_string());
            }
            Some("move") => {
                let n = m["reply"].as_u64().unwrap_or(1) as usize;
                let segments: Vec<[f32; 4]> = (0..n).map(|i| [f("x") + i as f32, f("y"), f("x"), f("y") + i as f32]).collect();
                self.reply(&id, &json!(segments).to_string());
            }
            Some("push") => {
                let mesh = mesh(m["n"].as_u64().unwrap_or(8) as usize, 1, 11);
                let (bytes, _) = encode(&mesh, m["enc"].as_str().unwrap_or("json"));
                let text = String::from_utf8(bytes).unwrap_or_default();
                let data = if m["enc"] == "b64" { format!("\"{text}\".length") } else { format!("({text}).pos.length") };
                self.reply(&id, &data);
            }
            Some("progress") => {
                self.write(&m["report"]);
                self.reply(&id, "true");
            }
            Some("done") => {
                self.write(&m["report"]);
                self.ok = true;
                el.exit();
            }
            _ => {}
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            el.exit();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let limit = self.started + Duration::from_secs(600);
        if Instant::now() >= limit {
            eprintln!("time limit");
            return el.exit();
        }
        el.set_control_flow(ControlFlow::WaitUntil(limit));
    }
}

fn main() {
    let mut argv = std::env::args().skip(1);
    let report_path = argv.next().unwrap_or_else(|| "report.json".into());
    let args = argv.next().unwrap_or_default();
    let el = EventLoop::<String>::with_user_event().build().expect("event loop");
    let mut app = App { proxy: el.create_proxy(), args, report_path, window: None, view: None, picker: None, started: Instant::now(), ok: false };
    el.run_app(&mut app).expect("run");
    std::process::exit(if app.ok { 0 } else { 1 });
}
