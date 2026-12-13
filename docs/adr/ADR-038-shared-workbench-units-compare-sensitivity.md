# ADR-038: Shared US/SI display toggle, A/B compare, and sensitivity chart in `page_host` / `html_kit`

Status: accepted 2026-12-12. Builds on ADR-030 (the kit) and ADR-032 / 033 / 034.

## Context

Every engineering workbench stores and solves in US customary units (`in`, `lbf`, `psi`, `ksi`, `deg F`), while engineers routinely need SI display (`mm`, `N`, `MPa`, `GPa`, `°C`), side-by-side A/B comparison against a pinned baseline, and a fast ranking of which inputs govern the active margin. Adding those per-workbench would duplicate conversion, pinning, and finite-difference logic across five hosts.

## Decision

- **Display-only US/SI toggle (`units.rs`, `page_host/si.rs`, `materials_host`)**:
  - `units::Si::showing()` and `page_host::si` convert snapshots, sketches, and 3D scene fields/legends at the bridge boundary, keeping case files, reports, and solver state strictly in US customary units.
  - Typed entries and Material Lookup floor sliders convert back via `units::to_us` before validation so switching units and re-typing the shown value leaves the underlying US value unchanged.
  - Preference persists via `DisplaySettings.si` (`with_stored_units()`). Search and Taper Surface are excluded as non-applicable.
- **Generic A/B Compare (`page_host/bridge.rs`, `html_kit/ui/panes.js`)**:
  - `PageAct::{Pin, Unpin}` stores an in-memory `(card, label, text_us, text_si)` baseline across inputs and results and inserts a `DockItem::Compare` (`Metric`, `A`, `B`, `Δ`) card after the first results card.
- **Background Sensitivity Chart (`Authoring::study()`, `page_host/sensitivity.rs`)**:
  - Workbenches expose `Authoring::study()` cloning the model and calling the direct solver (implemented for Bushing, Eccentric, Lug, Preload, and Pressure Vessel).
  - `SensitivityRunner` runs central `±5%` finite differences (with a `0.01` step for zero values) on a background thread with `AtomicBool` cancellation, progress reporting, and stale detection on input edits, emitting `DockItem::Bars`.

## Consequences

- `page_host::bench` baseline vs. post-change release measurements:
  - Baseline (before): bushing `1082 ms` open / `3.84 ms` tick / `460 ms` edit; eccentric `8.06 ms` / `0.605 ms` / `1.15 ms`; lug `22.5 ms` / `1.29 ms` / `4.32 ms`; preload `19.9 ms` / `2.19 ms` / `8.96 ms`.
  - After (`cargo test --release -p app-tui --lib page_host::bench -- --ignored --nocapture`): bushing `279.4 ms` open / `0.89 ms` tick / `334.3 ms` edit (`20.0 KB`); eccentric `1.38 ms` / `0.43 ms` / `0.70 ms` (`8.5 KB`); lug `3.51 ms` / `0.95 ms` / `3.08 ms` (`7.8 KB`); preload `3.72 ms` / `1.12 ms` / `4.36 ms` (`27.2 KB`).
- Changes to `page_host/` or `html_kit/` must pass the `bushing`, `eccentric`, `lug`, `preload`, `pressure-vessel`, and `materials` self tests.
