//! The Material Lookup workbench as a window of its own (`--gpu-materials-html`): the HTML page in `ui/` over
//! `MaterialsSession`, which is the shared `MaterialLookupState` (also the Lug picker's, the Thread Workbench's and the
//! terminal FEA Workbench's material browser). Decision: `docs/adr/ADR-032-materials-html-window.md`; the inventory
//! (ML-01..15) and what each became: `docs/materials-workbench-redesign.md`. Windows uses WebView2, macOS the system
//! WebKit; the window, the runtime choice and the shared page files are `html_kit` (ADR-030).
//!
//! `session` and `bridge` have no window and are tested everywhere; `window` needs a web view.

pub mod bridge;
pub mod session;
pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::Path;

pub use crate::html_kit::Launch;

/// Open the window (`--gpu-materials-html`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_process(path))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Material Lookup window needs Windows (WebView2) or macOS".into())
    }
}

#[cfg(test)]
mod tests;
