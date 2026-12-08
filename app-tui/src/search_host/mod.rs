//! The Search workbench as a window of its own (`--gpu-search-html`): the HTML page in `ui/` over the one Search
//! backend, `SearchSession`. The window, the runtime choice and the shared page files are `html_kit` (ADR-030);
//! nothing is served from a network and the page talks to the program by message.
//!
//! `model` and `bridge` have no window and are tested everywhere; `window` needs a web view.

pub mod bridge;
pub mod model;
pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::Path;

pub use crate::html_kit::Launch;

/// Open the window (`--gpu-search-html [folder]`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_process(path))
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
    fn the_page_assets_are_built_in_and_forbid_the_network() {
        crate::html_kit::assets::check_page(ui::asset, "Search");
        // The Search page loads its own pop.js as well.
        assert!(ui::asset("pop.js").is_some());
    }
}
