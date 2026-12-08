//! The Bushing workbench as a window of its own (`--gpu-bushing-html [case]`): the HTML page in `ui/` over the one
//! Bushing backend, `BushingSession` (decision: `docs/adr/ADR-028-bushing-html-window.md`). Windows uses WebView2,
//! macOS the system WebKit, like the Taper Surface and Search windows (`taper_host`, `search_host`); nothing is served
//! from a network and the page talks to the program by message.
//!
//! `model` and `bridge` have no window and are tested everywhere; `window` needs a web view.

pub mod bridge;
pub mod draw;
pub mod model;
pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::{Path, PathBuf};

/// How this window was started.
#[derive(Debug, PartialEq)]
pub struct Launch {
    /// The case file (`None`: `bushing-case.json` in the working folder).
    pub case: Option<PathBuf>,
    /// `Some`: self test, writing its report here when given.
    pub selftest: Option<Option<PathBuf>>,
}

impl Launch {
    pub fn from_args(path: &Path, report: Option<PathBuf>) -> Self {
        if path.as_os_str() == "--selftest" {
            Self { case: None, selftest: Some(report) }
        } else {
            Self { case: (!path.as_os_str().is_empty()).then(|| path.to_path_buf()), selftest: None }
        }
    }
}

/// Open the window (`--gpu-bushing-html [case]`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_args(path, std::env::args_os().nth(3).map(PathBuf::from)))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Bushing window needs Windows (WebView2) or macOS".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selftest_and_case_arguments_are_recognised() {
        assert_eq!(Launch::from_args(Path::new("--selftest"), Some("r.txt".into())).selftest, Some(Some("r.txt".into())));
        assert_eq!(Launch::from_args(Path::new(""), None), Launch { case: None, selftest: None });
        assert_eq!(Launch::from_args(Path::new("/x/case.json"), None).case, Some("/x/case.json".into()));
    }

    #[test]
    fn the_page_assets_are_built_in_and_forbid_the_network() {
        let (_, page) = ui::asset("/index.html").unwrap();
        let page = std::str::from_utf8(page).unwrap();
        assert!(page.contains("default-src 'none'"));
        for name in ["app.js", "style.css", "index.html"] {
            let (_, bytes) = ui::asset(name).unwrap();
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(!text.contains("http://") && !text.contains("https://"), "{name} names a web address");
        }
        assert!(ui::asset("../Cargo.toml").is_none());
    }
}
