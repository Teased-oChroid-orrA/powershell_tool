//! What the HTML workbench pages that sit on an editor session share (Bushing, Eccentric Bushing): the session's own
//! `Workbench` (the data the native window drew) as JSON snapshots with an action table (`model`), the bridge that feeds
//! the page's messages to the session and turns what changed into messages for the page (`bridge`, headless and tested
//! everywhere), and the 3D picture and dimensioned drawings as messages (`draw`), and all of those in SI when the person asks (`si`).
//! Decision:
//! `docs/adr/ADR-028-bushing-html-window.md`, `docs/adr/ADR-031-eccentric-html-window.md`.

#[cfg(test)]
mod bench;
pub mod bridge;
pub mod draw;
pub mod model;
pub mod sensitivity;
mod si;
