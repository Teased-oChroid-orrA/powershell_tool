//! The Bushing workbench as a window of its own (`--gpu-bushing-html [case]`): the HTML page in `ui/` over the one
//! Bushing backend, `BushingSession` (decision: `docs/adr/ADR-028-bushing-html-window.md`). Windows uses WebView2,
//! macOS the system WebKit; the window, the runtime choice and the shared page files are `html_kit` (ADR-030). Nothing
//! is served from a network and the page talks to the program by message.
//!
//! The snapshot and the bridge are `page_host` (shared with Eccentric Bushing) and have no window, so they are tested
//! everywhere; `window` needs a web view.

pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::Path;

pub use crate::html_kit::Launch;

/// Open the window (`--gpu-bushing-html [case]`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_process(path))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Bushing window needs Windows (WebView2) or macOS".into())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    fn the_page_assets_are_built_in_and_forbid_the_network() {
        crate::html_kit::assets::check_page(ui::asset, "Bushing");
        assert!(ui::asset("view.js").is_some() && ui::asset("panes.js").is_some());
    }
}
