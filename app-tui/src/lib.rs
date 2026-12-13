//! Library crate for the ratatui terminal head. Splitting a `lib.rs` out
//! from `main.rs` (a thin binary that just does terminal lifecycle + calls
//! into here) lets every module's `#[cfg(test)]` unit tests run via
//! `cargo test -p app-tui --lib` without needing a live terminal - the
//! plan's "model layer must be fully headless-testable" rule applies to
//! the whole crate, not just the toolbox model modules.

pub mod app;
pub mod bushing_host;
pub mod eccentric_host;
pub mod preload_host;
pub mod pressure_host;
pub mod command_palette;
pub mod console;
pub mod debug_log;
pub mod format;
pub mod html_kit;
pub mod library;
pub mod lug_host;
pub mod margins_host;
pub mod materials_host;
pub mod modal;
pub mod mouse;
pub mod nav;
pub mod notifications;
pub mod page_host;
pub mod paths;
pub mod search_host;
pub mod taper_host;
pub mod theme;
pub mod toolboxes;
pub mod units;
pub mod widgets;

pub mod gpu_viewer;

pub mod persistence;
