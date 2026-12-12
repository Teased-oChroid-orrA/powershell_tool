//! The shared parts of the HTML workbench windows (Taper Surface, Search, Bushing and the ports to come): one page
//! protocol window, one web view runtime choice, one set of page assets (style sheets, page glue, the vendored
//! NumberFlow). Decision: `docs/adr/ADR-030-html-workbench-kit.md`. What a new workbench writes, and the checklist:
//! `app-tui/src/html_kit/AGENTS.md`.
//!
//! Everything but `window` has no web view and is tested everywhere; `window` needs Windows (WebView2) or macOS.

pub mod assets;
pub mod launch;
#[cfg(all(feature = "gpu-viewer", target_os = "macos"))]
mod macos;
pub mod runtime;
#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
pub mod window;

pub use launch::Launch;
