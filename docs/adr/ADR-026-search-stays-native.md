# ADR-026: The Search workbench stays a native egui page; the redesign restyles it

Status: Superseded by ADR-027 (2026-12-06). Was: Accepted (owner, 2026-12-06: approved Search mockup B, `.audit/search-workbench-modern-mockup-b.html`, asked
that no existing Search feature be lost). Complements ADR-024 (workbenches are tabs of the dashboard window) and
ADR-025 (the one HTML workbench is a process of its own).

## Problem

The owner asked for Search in the modern style of the Taper Surface workbench. Two routes exist: an HTML page in a
web view (ADR-025) or a new look for the native page.

## Decision

Search keeps its native egui page. Only the look and the layout change: a spotlight start page before the first run,
a compact bar, a stats strip, facet menus, a result feed, a preview card and a floating run capsule afterwards
(`docs/search-workbench-redesign.md`). The new drawing code is Search-only (`gui/document/search.rs`,
`gui/document/search/feed.rs`); Materials and Stackup keep the shared `Document` look.

## Evidence

- ADR-025 point 4: an HTML workbench cannot be a tab, it runs as a process of its own. Search is a parked tab of the
  dashboard (ADR-024) with hand-offs and page-state parking; an HTML page would leave that model.
- The Taper host exists on Windows (WebView2) and macOS only (`taper_host/mod.rs`); Linux builds report it
  unavailable. Search runs on every platform and its tests run on the Ubuntu runner. An HTML page would drop Linux
  and make WebView2 a requirement of the project's core workbench (offline, no-admin rule).
- The Search page is about 100 `SearchAct` actions and a 2.9k-line test suite over the `Document` model, with one
  run path shared with the terminal toolbox (`toolboxes::search::apply_event`). A web-view bridge would duplicate all
  of it.

## Consequences

- No new runtime dependency; every platform keeps Search.
- The look is painted in egui (no backdrop blur): translucent fills, soft shadows, large radii, palette roles only,
  so every library and circadian theme still applies.
- The per-file progress, background ticker and in-flight status requirement stays: the run capsule lists every file
  being read.

## Rejected

An HTML front end for Search (loses Linux, leaves the tab model, duplicates the action layer).
