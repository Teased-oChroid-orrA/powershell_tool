# ADR-039: Graphite Amber Unified Design System

Status: accepted 2026-12-13. Builds on ADR-030 (`html_kit`) and `app-tui/src/gpu_viewer/gui/theme.rs`.

## Context

The default Circadian palette (`warm_dark` / `paper`) paired warm sepia browns (`#211E19` / `#302A21`) with soft amber (`#D6A85F`), while `workbench.css` and `search_host` carried hardcoded orange (`#d96b2b` / `#ffc47a`) and indigo (`#8b8cff`) fallbacks. Across the nine HTML workbenches and the native egui windows, users requested a crisper, modern CAD-grade visual hierarchy with higher structural clarity and one unified token source.

## Decision

- **Default Circadian Palette -> Graphite Amber (`theme.rs`)**:
  - **Dark (`DEFAULT_WARMTH = 0.5`)**: `bg: #0E1117`, `panel: #141922`, `raised: #1B222F`, `side: #090C11`, `line: #2A3446`, `text: #F1F5F9`, `dim: #CBD5E1`, `muted: #8B98A9`, `accent: #F59E0B`, `link: #FBBF24`, `select: #322614`, `on_accent: #1A1002`, `good: #22C55E`, `warn: #F59E0B`, `bad: #F87171`.
  - **Light (`w = 0.0`)**: `bg: #EEF2F6`, `panel: #FFFFFF`, `raised: #F8FAFC`, `side: #E4EAF1`, `line: #CBD5E1`, `text: #0F172A`, `dim: #334155`, `muted: #5B687A`, `accent: #B45309`, `link: #92400E`, `select: #FDE68A`, `on_accent: #FFFFFF`, `good: #15803D`, `warn: #B45309`, `bad: #DC2626`.
  - **Warm Heritage Preserved (`theme_library.rs`)**: Added `"warm-heritage"` (`Warm Heritage`) as the 7th library palette so users who prefer the classic warm dark brown scheme can select it at any time.
- **Shared HTML Kit (`html_kit/ui/`) & Host UIs**:
  - Removed hardcoded orange/indigo hex literals from `.mark`, `button.primary`, `.badge.warn`, `.busy::before`, `.run .bar i`, and `.mark` SVG strokes (`stroke="currentColor"`), deriving them from `--accent` and `--accentInk` (`color_scheme` / `palette_message`).
  - Refined 1px architectural hairlines (`--line`), flat header/step rhythm, crisp left-accented `.hero` verdict card, and slate light-mode drop shadow (`#0f172a24`).

## Consequences

- Every native egui window and all nine HTML workbenches (Taper, Search, Bushing, Eccentric, Lug, Preload, Pressure Vessel, Material Lookup, Margin Summary) share the Graphite Amber token system automatically and pass all WCAG contrast floors in `theme::tests`.
