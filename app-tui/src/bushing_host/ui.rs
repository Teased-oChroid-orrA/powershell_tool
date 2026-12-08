//! The Bushing page's own files, built into the program; the shared ones (style sheets, page glue, NumberFlow) are
//! `html_kit::assets`.

use crate::html_kit::assets::{self, Asset, CSS, HTML, JS};

/// A page asset, or `None`.
pub fn asset(path: &str) -> Option<Asset> {
    Some(match path.trim_start_matches('/') {
        "" | "index.html" => (HTML, include_bytes!("ui/index.html")),
        "style.css" => (CSS, include_bytes!("ui/style.css")),
        "view.js" => (JS, include_bytes!("ui/view.js")),
        "app.js" => (JS, include_bytes!("ui/app.js")),
        other => return assets::asset(other),
    })
}
