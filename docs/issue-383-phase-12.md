# Issue 383, Phase 12: short-engagement caution on the analytical screen

2026-11-28. Owner answered "Yes, add warning" to the Phase 11 question about the analytical screen.

## Change
- `fastened-joint-solver/src/thread_capability.rs`: `Analysis::warnings`, `SHORT_ENGAGEMENT_PITCHES = 2.0`, `SHORT_ENGAGEMENT_WARNING`. `compute` adds the warning for `Family::Tapped` when `inner.engagement < 2 / tpi` (strict; exactly 2 pitches does not warn). Capacities are untouched.
- `app-tui/src/gpu_viewer/editor/thread_workbench.rs`: the limits card shows `Caution: ...` (warn tone) and the text report prints it, next to the `Needs:` / `Missing:` lines. It follows the changed (damaged / entered) case, so ineffective entry turns that shorten the engagement trigger it.
- Test `short_parent_engagement_warns_without_changing_capacity`: 1.9 pitch warns, 2.0 does not, 10.5 pitch (baseline) does not, the stripping row equals area x strength exactly, Keensert does not warn.

## Basis and limits
Threshold is the longest engagement the Wu series covers (S3 = 1.9 pitch). It is a range of public data, not a derived limit: Wu sheets are 1.5 mm thin, friction-drilled or formed, helical, with minimum (not measured) parent properties. The caution says so. No knockdown factor is applied (Phase 11: a factor needs more than one series).

## Open (unchanged)
Item 2 (mesh-dependent ideal-plastic collapse peak), items 3 and 4 (matched physical specimens): see `docs/issue-383-phase-11.md` and the Item 2 section below once written.
