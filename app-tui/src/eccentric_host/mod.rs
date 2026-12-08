//! The Eccentric Bushing workbench as a window of its own (`--gpu-eccentric-html [case]`): the HTML page in `ui/` over the
//! one Eccentric backend, `EccentricSession` (decision: `docs/adr/ADR-031-eccentric-html-window.md`). Windows uses WebView2,
//! macOS the system WebKit; the window, the runtime choice and the shared page files are `html_kit` (ADR-030). The
//! snapshot and the bridge are `page_host` (shared with Bushing) and have no window, so they are tested everywhere.

pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::Path;

pub use crate::html_kit::Launch;

/// Open the window (`--gpu-eccentric-html [case]`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_process(path))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Eccentric Bushing window needs Windows (WebView2) or macOS".into())
    }
}

#[cfg(test)]
mod tests;
