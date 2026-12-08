//! The Eccentric Bushing page's own files, built into the program; the shared ones (style sheets, page glue, the panes
//! and the 3D view) are `html_kit::assets`.

use crate::html_kit::assets::{self, Asset, HTML, JS};

/// A page asset, or `None`.
pub fn asset(path: &str) -> Option<Asset> {
    Some(match path.trim_start_matches('/') {
        "" | "index.html" => (HTML, include_bytes!("ui/index.html")),
        "app.js" => (JS, include_bytes!("ui/app.js")),
        other => return assets::asset(other),
    })
}
