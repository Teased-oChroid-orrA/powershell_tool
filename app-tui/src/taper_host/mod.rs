//! Host of the Taper Surface workbench (`--gpu-taper [project]`): a native window holding the HTML front end of the
//! `taper-surface` crate. Windows uses WebView2, macOS the system WebKit. There is no server and no network: the
//! page is served from the program over a private protocol and talks to it by message.
//!
//! This module is the part without a window (options, runtime choice, files), so it is tested everywhere.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use taper_surface::project::Project;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

/// Open the window on `path` (empty: restore the last session). `--selftest [report]` drives the page and exits.
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_args(path, std::env::args_os().nth(3).map(PathBuf::from)))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Taper Surface window needs Windows (WebView2) or macOS".into())
    }
}

/// How this window was started.
#[derive(Debug, PartialEq)]
pub struct Launch {
    /// Project file to open.
    pub file: Option<PathBuf>,
    /// `Some`: self test, writing its report here when given.
    pub selftest: Option<Option<PathBuf>>,
}

impl Launch {
    pub fn from_args(path: &Path, report: Option<PathBuf>) -> Self {
        if path.as_os_str() == "--selftest" {
            Self { file: None, selftest: Some(report) }
        } else {
            Self { file: (!path.as_os_str().is_empty()).then(|| path.to_path_buf()), selftest: None }
        }
    }
}

const RUNTIME_PREFIX: &str = "Microsoft.WebView2.FixedVersionRuntime.";
const RUNTIME_EXE: &str = "msedgewebview2.exe";
const MAX_FILE: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// WebView2 Fixed Version folder chosen by the user; `None`: automatic.
    pub webview_folder: Option<PathBuf>,
}

/// The folder holding `msedgewebview2.exe` at or one level inside `folder`, if WebView2 may run from there.
pub fn runtime_folder(folder: &Path) -> Result<PathBuf, String> {
    let text = folder.to_string_lossy().replace('/', "\\").to_lowercase();
    if text.starts_with("\\\\") && !text.starts_with("\\\\?\\") {
        return Err("WebView2 cannot run from a network (UNC) folder. Copy it to a local disk.".into());
    }
    if text.contains("\\edge\\application") {
        return Err("The folder of the Edge browser cannot be used as a WebView2 runtime.".into());
    }
    if folder.join(RUNTIME_EXE).is_file() {
        return Ok(folder.to_path_buf());
    }
    // An archive often unpacks into a folder of the same name inside the chosen one.
    let inner: Vec<PathBuf> = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?.flatten().map(|e| e.path()).filter(|p| p.join(RUNTIME_EXE).is_file()).collect();
    match inner.as_slice() {
        [only] => Ok(only.clone()),
        _ => Err(format!("{} does not hold {RUNTIME_EXE}.", folder.display())),
    }
}

/// Version numbers in a runtime folder name, for picking the newest.
fn version(name: &str) -> Vec<u32> {
    name.trim_start_matches(RUNTIME_PREFIX).split('.').map_while(|p| p.parse().ok()).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Runtime {
    /// A Fixed Version folder.
    Folder(PathBuf),
    /// The runtime installed in Windows.
    Installed,
}

/// The chosen folder, else the newest Fixed Version folder beside the program, else the installed runtime; with a
/// sentence when the chosen folder cannot be used.
pub fn choose_runtime(chosen: Option<&Path>, beside: &Path) -> (Runtime, Option<String>) {
    let mut problem = None;
    if let Some(folder) = chosen {
        match runtime_folder(folder) {
            Ok(f) => return (Runtime::Folder(f), None),
            Err(e) => problem = Some(format!("The chosen folder is not used: {e}")),
        }
    }
    let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(beside)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with(RUNTIME_PREFIX) {
                return None;
            }
            runtime_folder(&e.path()).ok().map(|f| (version(&name), f))
        })
        .collect();
    found.sort();
    (found.pop().map_or(Runtime::Installed, |f| Runtime::Folder(f.1)), problem)
}

/// The access Windows 10 needs on a copied Fixed Version folder (app container SIDs).
pub fn grant_arguments(folder: &Path) -> [[String; 3]; 2] {
    ["*S-1-15-2-2", "*S-1-15-2-1"].map(|sid| [folder.to_string_lossy().into_owned(), "/grant".into(), format!("{sid}:(OI)(CI)(RX)")])
}

fn command_line(a: &[String; 3]) -> String {
    format!("icacls \"{}\" {} \"{}\"", a[0], a[1], a[2])
}

/// The files the window keeps: options and the autosaved session, in one folder.
pub struct Store {
    pub dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Autosave {
    path: Option<String>,
    text: String,
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
    /// `<app data>/taper-surface`.
    pub fn default_dir() -> PathBuf {
        crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("taper-surface")
    }
    pub fn options(&self) -> Options {
        std::fs::read_to_string(self.dir.join("options.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save_options(&self, options: &Options) -> Result<(), String> {
        let text = serde_json::to_string_pretty(options).map_err(|e| e.to_string())?;
        crate::persistence::write(self.dir.join("options.json"), text).map_err(|e| format!("The option could not be saved: {e}"))
    }
    pub fn autosave(&self, text: &str, path: Option<&str>) -> Result<(), String> {
        let data = serde_json::to_string(&Autosave { path: path.map(str::to_string), text: text.to_string() }).map_err(|e| e.to_string())?;
        crate::persistence::write(self.dir.join("autosave.json"), data).map_err(|e| format!("Autosave failed: {e}"))
    }
    /// What the window starts with: the file asked for, else the last session.
    pub fn restore(&self, file: Option<&Path>) -> Value {
        if let Some(file) = file {
            return match read_text(file) {
                Ok(text) => json!({"text": text, "path": file.to_string_lossy()}),
                Err(e) => json!({"text": null, "path": null, "problem": e}),
            };
        }
        let saved = self.dir.join("autosave.json");
        let Ok(data) = std::fs::read_to_string(&saved) else { return json!({"text": null, "path": null}) };
        match serde_json::from_str::<Autosave>(&data).map_err(|e| e.to_string()).and_then(|a| Project::from_json(&a.text).map(|_| a)) {
            Ok(a) => json!({"text": a.text, "path": a.path}),
            Err(e) => {
                // Set it aside: the next autosave must not destroy a session this program cannot read.
                let aside = self.dir.join("autosave.unread.json");
                let kept = std::fs::rename(&saved, &aside).is_ok();
                let place = if kept { format!(" It was kept as {}.", aside.display()) } else { String::new() };
                json!({"text": null, "path": null, "problem": format!("The last session could not be read: {e}.{place}")})
            }
        }
    }
    /// The Options dialog's view of the runtime. `active` is what this window started with.
    pub fn runtime_report(&self, active: &str, problem: Option<&str>, beside: &Path) -> Value {
        let options = self.options();
        let (next, why) = choose_runtime(options.webview_folder.as_deref(), beside);
        let commands: Vec<String> = match &next {
            Runtime::Folder(f) if cfg!(windows) => grant_arguments(f).iter().map(command_line).collect(),
            _ => Vec::new(),
        };
        json!({"supported": cfg!(windows), "active": active, "folder": options.webview_folder.map(|f| f.to_string_lossy().into_owned()), "problem": why.or_else(|| problem.map(str::to_string)), "commands": commands})
    }
}

pub fn read_text(file: &Path) -> Result<String, String> {
    let size = std::fs::metadata(file).map_err(|e| format!("{}: {e}", file.display()))?.len();
    if size > MAX_FILE {
        return Err(format!("{} is too large to open.", file.display()));
    }
    std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))
}

/// Write a project (keeping the previous copy) or an export.
pub fn write_text(file: &Path, text: &str, project: bool) -> Result<(), String> {
    let done = if project { crate::persistence::write(file, text) } else { std::fs::write(file, text) };
    done.map_err(|e| format!("{} could not be written: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_runtime(root: &Path, relative: &str) -> PathBuf {
        let dir = root.join(relative);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(RUNTIME_EXE), b"").unwrap();
        dir
    }

    #[test]
    fn the_newest_runtime_beside_the_program_is_used_unless_a_folder_is_chosen() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(choose_runtime(None, root.path()), (Runtime::Installed, None));
        fake_runtime(root.path(), "Microsoft.WebView2.FixedVersionRuntime.99.0.1.2.x64");
        let newest = fake_runtime(root.path(), "Microsoft.WebView2.FixedVersionRuntime.158.0.4370.61.x64");
        assert_eq!(choose_runtime(None, root.path()), (Runtime::Folder(newest.clone()), None));
        let chosen = fake_runtime(root.path(), "elsewhere/inside");
        assert_eq!(choose_runtime(Some(&root.path().join("elsewhere")), root.path()), (Runtime::Folder(chosen), None), "one level in is found");
        let (runtime, problem) = choose_runtime(Some(&root.path().join("nothing")), root.path());
        assert_eq!(runtime, Runtime::Folder(newest));
        assert!(problem.unwrap().contains("not used"));
    }

    #[test]
    fn network_and_edge_folders_are_refused() {
        for bad in [r"\\server\share\runtime", r"C:\Program Files (x86)\Microsoft\Edge\Application\120.0.0.0"] {
            assert!(runtime_folder(Path::new(bad)).is_err(), "{bad}");
        }
        let [a, _] = grant_arguments(Path::new("C:\\a b"));
        assert_eq!(command_line(&a), "icacls \"C:\\a b\" /grant \"*S-1-15-2-2:(OI)(CI)(RX)\"");
    }

    #[test]
    fn the_last_session_is_restored_and_an_unreadable_one_is_set_aside() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::new(root.path().join("data"));
        assert_eq!(store.restore(None)["text"], Value::Null);
        let text = taper_surface::api::sample().to_json();
        store.autosave(&text, Some("/x/a.taper.json")).unwrap();
        assert_eq!(store.restore(None)["text"], json!(text));
        assert_eq!(store.restore(None)["path"], json!("/x/a.taper.json"));
        store.autosave("{\"schema\":99}", None).unwrap();
        assert!(store.restore(None)["problem"].as_str().unwrap().contains("kept as"));
        assert!(root.path().join("data/autosave.unread.json").is_file());
        assert!(store.restore(Some(Path::new("/no/such/file")))["problem"].is_string());
    }

    #[test]
    fn options_round_trip() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::new(root.path().to_path_buf());
        assert_eq!(store.options(), Options::default());
        let chosen = Options { webview_folder: Some(root.path().join("wv")) };
        store.save_options(&chosen).unwrap();
        assert_eq!(store.options(), chosen);
    }

    #[test]
    fn selftest_is_recognised() {
        assert_eq!(Launch::from_args(Path::new("--selftest"), Some("r.txt".into())).selftest, Some(Some("r.txt".into())));
        assert_eq!(Launch::from_args(Path::new(""), None), Launch { file: None, selftest: None });
        assert_eq!(Launch::from_args(Path::new("a.json"), None).file, Some("a.json".into()));
    }

    #[test]
    fn the_page_assets_are_built_in_and_forbid_the_network() {
        let (_, page) = taper_surface::ui::asset("/index.html").unwrap();
        let page = std::str::from_utf8(page).unwrap();
        assert!(page.contains("default-src 'none'"));
        for name in ["app.js", "style.css", "index.html", "numberflow.js", "vendor/index.mjs", "vendor/lite.mjs", "vendor/ssr-DvIINv8w.mjs", "vendor/csp.mjs", "vendor/plugins.mjs", "vendor/esm-env.mjs"] {
            let (_, bytes) = taper_surface::ui::asset(name).unwrap();
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(!text.contains("http://") && !text.contains("https://"), "{name} names a web address");
        }
        assert!(taper_surface::ui::asset("../Cargo.toml").is_none());
    }
}
