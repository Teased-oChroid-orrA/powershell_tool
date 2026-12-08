//! The page files every HTML workbench shares, built into the program: the window serves these and nothing else. A
//! host's own `ui::asset` answers for its own files and falls back to `asset` here, so the style sheets, the page glue
//! and the one vendored NumberFlow copy have one owner.

/// `(content type, bytes)` of a page asset.
pub type Asset = (&'static str, &'static [u8]);

pub const HTML: &str = "text/html; charset=utf-8";
pub const CSS: &str = "text/css; charset=utf-8";
pub const JS: &str = "text/javascript; charset=utf-8";

/// The Content-Security-Policy every page carries in its own `<meta http-equiv>` (no network, scripts only from the
/// program). A test per host checks the page says exactly this.
pub const CSP: &str = "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'self'; img-src data:; base-uri 'none'; form-action 'none'";

/// A shared file, or `None`. `numberflow.js` and `vendor/*.mjs` are the vendored NumberFlow (MIT, THIRD-PARTY-NOTICES.md).
pub fn asset(path: &str) -> Option<Asset> {
    Some(match path.trim_start_matches('/') {
        "kit.css" => (CSS, include_bytes!("ui/kit.css")),
        "workbench.css" => (CSS, include_bytes!("ui/workbench.css")),
        "kit.js" => (JS, include_bytes!("ui/kit.js")),
        "panes.css" => (CSS, include_bytes!("ui/panes.css")),
        "panes.js" => (JS, include_bytes!("ui/panes.js")),
        "view.js" => (JS, include_bytes!("ui/view.js")),
        "numberflow.js" => (JS, include_bytes!("ui/numberflow.js")),
        "vendor/index.mjs" => (JS, include_bytes!("ui/vendor/index.mjs")),
        "vendor/lite.mjs" => (JS, include_bytes!("ui/vendor/lite.mjs")),
        "vendor/ssr-DvIINv8w.mjs" => (JS, include_bytes!("ui/vendor/ssr-DvIINv8w.mjs")),
        "vendor/csp.mjs" => (JS, include_bytes!("ui/vendor/csp.mjs")),
        "vendor/plugins.mjs" => (JS, include_bytes!("ui/vendor/plugins.mjs")),
        "vendor/esm-env.mjs" => (JS, include_bytes!("ui/vendor/esm-env.mjs")),
        _ => return None,
    })
}

/// What a host's page must satisfy; one call from each host's tests.
#[cfg(test)]
pub fn check_page(asset: fn(&str) -> Option<Asset>, title: &str) {
    fn text(a: Asset) -> &'static str {
        std::str::from_utf8(a.1).unwrap()
    }
    /// The `./x` modules a script imports (`import … from './x'`, `import './x'`).
    fn imports(src: &str) -> Vec<String> {
        let mut v = Vec::new();
        for part in src.split("from ").skip(1).chain(src.split("import '").skip(1)).chain(src.split("import \"").skip(1)) {
            let part = part.trim_start_matches(['\'', '"']);
            if let (Some(rest), Some(end)) = (part.strip_prefix("./"), part.find(['\'', '"'])) {
                v.push(rest[..end - 2].to_string());
            }
        }
        v
    }
    /// Every `attr="…"` value that follows `<tag` in the page.
    fn refs<'a>(page: &'a str, tag: &str, attr: &str) -> Vec<&'a str> {
        page.split(&format!("<{tag}")).skip(1).filter_map(|t| t.split('>').next()?.split(&format!("{attr}=\"")).nth(1)?.split('"').next()).collect()
    }

    let page = text(asset("/index.html").unwrap_or_else(|| panic!("{title}: no index.html")));
    assert!(page.contains(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">")), "{title}: the page must carry the kit's CSP");
    // One element per id: the page finds each by `getElementById`, so a pasted-twice block hides behind the first copy and
    // the self test cannot see it (the Eccentric page once carried the centre and results panes twice).
    let mut ids: Vec<&str> = page.split('<').skip(1).filter_map(|t| t.split('>').next()?.split(" id=\"").nth(1)?.split('"').next()).collect();
    ids.sort_unstable();
    let twice: Vec<&str> = ids.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0]).collect();
    assert!(twice.is_empty(), "{title}: ids used twice in index.html: {twice:?}");
    let scripts = refs(page, "script", "src");
    let styles = refs(page, "link", "href");
    assert!(!scripts.is_empty() && !styles.is_empty(), "{title}: {scripts:?} {styles:?}");
    let first = |l: &[&str], name: &str| l.iter().position(|s| *s == name);
    assert!(first(&styles, "kit.css").is_some(), "{title}: kit.css is linked");
    if let Some(w) = first(&styles, "workbench.css") {
        assert!(first(&styles, "kit.css").unwrap() < w, "{title}: kit.css comes before workbench.css");
    }
    assert!(first(&scripts, "kit.js").is_some_and(|k| k == 0), "{title}: kit.js is the first script: {scripts:?}");
    for src in scripts.iter().chain(styles.iter()) {
        let body = asset(src).unwrap_or_else(|| panic!("{title}: {src} is not served"));
        for m in imports(text(body)) {
            // A module imports its siblings (`vendor/index.mjs` -> `vendor/lite.mjs`).
            let dir = src.rsplit_once('/').map_or("", |(d, _)| d);
            let path = if dir.is_empty() { m } else { format!("{dir}/{m}") };
            let sub = asset(&path).unwrap_or_else(|| panic!("{title}: {src} imports {path}, which is not served"));
            let sdir = path.rsplit_once('/').map_or("", |(d, _)| d);
            for m2 in imports(text(sub)) {
                let p2 = if sdir.is_empty() { m2 } else { format!("{sdir}/{m2}") };
                assert!(asset(&p2).is_some(), "{title}: {path} imports {p2}, which is not served");
            }
        }
        let t = text(body);
        assert!(!t.contains("http://") && !t.contains("https://"), "{title}: {src} names a web address");
    }
    assert!(text(asset("index.html").unwrap()).contains("default-src 'none'"));
    assert!(asset("../Cargo.toml").is_none() && asset("vendor/../kit.js").is_none(), "{title}: a path outside the page is not served");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_files_are_built_in_and_name_no_web_address() {
        for name in ["kit.css", "workbench.css", "panes.css", "kit.js", "panes.js", "view.js", "numberflow.js", "vendor/index.mjs", "vendor/lite.mjs", "vendor/ssr-DvIINv8w.mjs", "vendor/csp.mjs", "vendor/plugins.mjs", "vendor/esm-env.mjs"] {
            let (kind, bytes) = asset(name).unwrap_or_else(|| panic!("{name}"));
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(!text.contains("http://") && !text.contains("https://"), "{name} names a web address");
            assert!(kind.starts_with(if name.ends_with(".css") { "text/css" } else { "text/javascript" }));
        }
        assert!(asset("kit.js").is_some() && asset("/kit.js").is_some());
        assert!(asset("../Cargo.toml").is_none() && asset("app.js").is_none(), "a host's own files are not the kit's");
    }
}
