//! The page, built into the program: the window serves these and nothing else. The NumberFlow files are the ones the
//! Taper Surface page ships (`taper-surface/ui/`): one vendored copy, not two.

/// `(content type, bytes)` for a page asset, or `None`.
pub fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path.trim_start_matches('/') {
        "" | "index.html" => ("text/html; charset=utf-8", include_bytes!("ui/index.html")),
        "style.css" => ("text/css; charset=utf-8", include_bytes!("ui/style.css")),
        "app.js" => ("text/javascript; charset=utf-8", include_bytes!("ui/app.js")),
        "pop.js" => ("text/javascript; charset=utf-8", include_bytes!("ui/pop.js")),
        "numberflow.js" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/numberflow.js")),
        "vendor/index.mjs" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/vendor/index.mjs")),
        "vendor/lite.mjs" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/vendor/lite.mjs")),
        "vendor/ssr-DvIINv8w.mjs" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/vendor/ssr-DvIINv8w.mjs")),
        "vendor/csp.mjs" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/vendor/csp.mjs")),
        "vendor/plugins.mjs" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/vendor/plugins.mjs")),
        "vendor/esm-env.mjs" => ("text/javascript; charset=utf-8", include_bytes!("../../../taper-surface/ui/vendor/esm-env.mjs")),
        _ => return None,
    })
}
