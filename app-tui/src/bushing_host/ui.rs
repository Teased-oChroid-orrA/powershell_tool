//! The page, built into the program: the window serves these and nothing else.

/// `(content type, bytes)` for a page asset, or `None`.
pub fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path.trim_start_matches('/') {
        "" | "index.html" => ("text/html; charset=utf-8", include_bytes!("ui/index.html")),
        "style.css" => ("text/css; charset=utf-8", include_bytes!("ui/style.css")),
        "view.js" => ("text/javascript; charset=utf-8", include_bytes!("ui/view.js")),
        "app.js" => ("text/javascript; charset=utf-8", include_bytes!("ui/app.js")),
        _ => return None,
    })
}
