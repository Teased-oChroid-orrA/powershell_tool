//! The Search workbench as a window of its own (`--gpu-search-html`): the HTML page in `ui/` over the one Search
//! backend, `SearchSession`. Windows uses WebView2, macOS the system WebKit, like the Taper Surface window
//! (`taper_host`, ADR-025); nothing is served from a network and the page talks to the program by message.
//!
//! `model` and `bridge` have no window and are tested everywhere; `window` needs a web view.

pub mod bridge;
pub mod model;
pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::{Path, PathBuf};

/// How this window was started.
#[derive(Debug, PartialEq)]
pub struct Launch {
    /// Folder to search (empty: the saved one).
    pub folder: Option<PathBuf>,
    /// `Some`: self test, writing its report here when given.
    pub selftest: Option<Option<PathBuf>>,
}

impl Launch {
    pub fn from_args(path: &Path, report: Option<PathBuf>) -> Self {
        if path.as_os_str() == "--selftest" {
            Self { folder: None, selftest: Some(report) }
        } else {
            Self { folder: (!path.as_os_str().is_empty()).then(|| path.to_path_buf()), selftest: None }
        }
    }
}

/// Open the window (`--gpu-search-html [folder]`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        // The search and index stages are logged like the terminal toolbox's (no paths or terms, see debug_log).
        if path.as_os_str() != "--selftest" {
            crate::debug_log::init();
        }
        window::run(Launch::from_args(path, std::env::args_os().nth(3).map(PathBuf::from)))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Search window needs Windows (WebView2) or macOS".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selftest_is_recognised() {
        assert_eq!(Launch::from_args(Path::new("--selftest"), Some("r.txt".into())).selftest, Some(Some("r.txt".into())));
        assert_eq!(Launch::from_args(Path::new(""), None), Launch { folder: None, selftest: None });
        assert_eq!(Launch::from_args(Path::new("/x"), None).folder, Some("/x".into()));
    }

    #[test]
    fn the_page_assets_are_built_in_and_forbid_the_network() {
        let (_, page) = ui::asset("/index.html").unwrap();
        let page = std::str::from_utf8(page).unwrap();
        assert!(page.contains("default-src 'none'"));
        for name in ["app.js", "pop.js", "style.css", "index.html"] {
            let (_, bytes) = ui::asset(name).unwrap();
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(!text.contains("http://") && !text.contains("https://"), "{name} names a web address");
        }
        assert!(ui::asset("../Cargo.toml").is_none());
    }

    /// Every script the page loads, and every module those modules import, is served: a missing vendored file would
    /// silently leave the counters as plain text, which no other test notices.
    #[test]
    fn every_script_and_module_the_page_loads_is_served() {
        fn imports(text: &str) -> Vec<String> {
            let mut v = Vec::new();
            for part in text.split("from ").skip(1).chain(text.split("import '").skip(1).chain(text.split("import \"").skip(1))) {
                let part = part.trim_start_matches(['\'', '"']);
                if let Some(end) = part.find(['\'', '"']) {
                    if part.starts_with("./") {
                        v.push(part[2..end].to_string());
                    }
                }
            }
            v
        }
        let (_, page) = ui::asset("/index.html").unwrap();
        let page = std::str::from_utf8(page).unwrap();
        let scripts: Vec<&str> = page.split("<script").skip(1).filter_map(|t| t.split("src=\"").nth(1)?.split('"').next()).collect();
        assert!(scripts.contains(&"numberflow.js") && scripts.contains(&"app.js") && scripts.contains(&"pop.js"), "{scripts:?}");
        for src in scripts {
            let (_, bytes) = ui::asset(src).unwrap_or_else(|| panic!("{src} is not served"));
            if src.ends_with(".js") {
                let dir = src.rsplit_once('/').map_or("", |(d, _)| d);
                for m in imports(std::str::from_utf8(bytes).unwrap()) {
                    let path = if dir.is_empty() { m } else { format!("{dir}/{m}") };
                    let (_, b) = ui::asset(&path).unwrap_or_else(|| panic!("{src} imports {path}, which is not served"));
                    for m2 in imports(std::str::from_utf8(b).unwrap()) {
                        let p2 = format!("vendor/{m2}");
                        assert!(ui::asset(&p2).is_some(), "{path} imports {p2}, which is not served");
                    }
                }
            }
        }
    }
}
