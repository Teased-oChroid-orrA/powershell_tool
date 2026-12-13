# ADR-037: Margin Summary, one list of every saved case's verdict

Status: accepted (2026-12-12).

## Context

Each workbench saves cases as JSON and states a verdict only while that case is open. A project holds many cases; finding
the one that fails means opening each file in turn.

## Decision

A new HTML window (`--gpu-margins-html`, `app-tui/src/margins_host`, on `html_kit`, ADR-030) lists case files from picked
files and folders, runs each again with its own workbench's loader, solver and pass rule, and sorts them worst first.

- The per-workbench half is `gpu_viewer/editor/<workbench>/rollup.rs`, beside that workbench's session, so a change to
  its rule is made in one place. Each has a test that compares it with the workbench's own session.
- Results are computed, never stored: a case file holds inputs only, so a stored verdict would go stale unseen.
- Case files are only read. The report (self-contained HTML) and CSV are written where the person says, never over a
  `.json`.
- One background thread runs the cases, cheap kinds first. Cancel drops the queue; a solver without an interrupt finishes
  its current file unseen.
- A file that cannot be evaluated is a row (UNREADABLE), never a silent skip. Inputs the loader did not apply, or a
  failing check the workbench keeps outside its verdict, turn PASS into REVIEW.

## Limits

- Workbenches that state no margin (Fastener Holes, Hole Perpendicularity) give pass or fail only; Plate Edge cases hold no
  load and FEA files no allowable, so they read NO MARGIN.
- Preload: a case with no strength, service-load or slip check reads NO MARGIN here; its window reads PASS on the solve.
- Vessel and Preload windows word a failed case REVIEW; the summary words it FAIL.
- Taper Surface and Assembly Joints files are not listed.
