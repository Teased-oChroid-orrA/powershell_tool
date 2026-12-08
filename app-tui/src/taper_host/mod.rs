//! Host of the Taper Surface workbench (`--gpu-taper [project]`): a native window holding the HTML front end of the
//! `taper-surface` crate. Windows uses WebView2, macOS the system WebKit. There is no server and no network: the
//! page is served from the program over a private protocol and talks to it by message.
//!
//! The window, the runtime choice and the shared page files are `html_kit`; this module is what is Taper's own: the
//! project files (open, save, autosave, restore) and the solver thread. It has no window code of its own, so it is
//! tested everywhere.

use crate::html_kit::assets::Asset;
use crate::html_kit::runtime::Prefs;
pub use crate::html_kit::Launch;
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
        window::run(Launch::from_process(path))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Taper Surface window needs Windows (WebView2) or macOS".into())
    }
}

/// The page's files: Taper's own (`taper-surface/ui`), then the kit's.
pub fn asset(path: &str) -> Option<Asset> {
    taper_surface::ui::asset(path).or_else(|| crate::html_kit::assets::asset(path))
}

const MAX_FILE: u64 = 64 * 1024 * 1024;

/// The autosaved session, in the Taper Surface data folder (which also holds the shared options file).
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
        Prefs::default_dir()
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
    fn the_page_assets_are_built_in_and_forbid_the_network() {
        crate::html_kit::assets::check_page(asset, "Taper Surface");
    }
}
