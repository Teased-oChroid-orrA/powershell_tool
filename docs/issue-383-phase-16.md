# Issue 383, Phase 16: Wu 2021 Figure 8 digitized into the Evidence tables

2026-11-29. Wu et al. 2021 (Thin-Walled Structures 163:107653, M8x1.25 in 1.5 mm 6082-T6 sheet, thread stripping, 2 mm/min) Tables 3 and 4 were already in the offline Thread Workbench Evidence page (`wu-sheet.json`). This phase adds the representative load-deflection curves of Figure 8 (scenarios S1 to S4) beside them. Digitization only: no solver run, no gate, no capacity claim changes.

## What was added
- `app-tui/src/gpu_viewer/editor/thread_evidence/wu-figure8.json`: four curves (`id`, `color`, `points` of `travel_in` and `load_lbf`), same shape as `zhang-figure5.json`. Stored in inch and lbf; millimetre and kilonewton exist only in the page's secondary axis labels (`1 kN = 224.809 lbf`, `25.4 mm/in`).
- `thread_evidence.rs`: `GET wu/curves`; `valid_edits` accepts `wu_curve_x:<S1..S4>:<marker>` and `wu_curve_y:...` for existing markers only (x in 0..1 in, y in 0..100000 lbf, finite); the edit-count bound includes the Wu markers. `ZhangCurve`/`ZhangPoint` became `Curve`/`CurvePoint` (shared shape). The Evidence-HTML localhost/127.0.0.1 server, token, Host/Origin checks and the revision/409 mechanism are unchanged.
- Fix found on the way: `MAX_BODY` was 16 KB, which a save with every Zhang and Wu curve cell edited would have exceeded (about 700 edits); raised to 64 KB. Test `saving_every_curve_cell_fits_the_request_limit` sends the full set (above 16 KB) and expects 200.
- `tapped.html`: a trace-boundary notice, a four-curve plot (legend, marker dots, peak rings, triangles on the load axis at the Table 3 means, mm/kN secondary labels), a peak cross-check table, a per-scenario editable marker table (working value, immutable `source ≈` beneath), `Export Wu load-deflection CSV` (working and source values), reset and the edit counter cover `wu_curve_*` through the existing `wu_` prefix.
- Tests: `edits_survive_restart_and_reject_invalid_or_stale_writes` (route, persistence across restart, invalid ids / indices / trailing parts / out-of-range x rejected), `wu_figure8_curves_are_sane_and_peak_within_table3_scatter`, `saving_every_curve_cell_fits_the_request_limit`.

## Digitization method and uncertainty
- Source: the open manuscript (`tmp/pdfs/wu2021-thin-walled-structures.pdf`, page 27). Figure 8 is an embedded raster (1268 x 816 px, extracted with `pdfimages`, not re-rasterized), so reading is limited by that image.
- Calibration from the axis frame and tick marks: x = 0 at column 113 and 6 mm at 1240 (187.8 px/mm, 0.0053 mm/px); y = 0 at row 718 and 6 kN at 30 (114.7 px/kN, 0.0087 kN or 1.96 lbf per px). Tick centres were found by pixel scan, not by eye.
- Markers: solid S1 and dashed S2 were separated by black-pixel scans (S1 leftmost on the rise, S2 the next black cluster); the steep rise and drops were read along rows (centre x at a given load), flat parts along columns. S3 and S4 share one grey; they were separated by dash style and continuity. Every polyline was overlaid on the figure at 2x to 3x and checked; two markers were added where the overlay showed a missed shoulder.
- Marker count: S1 43, S2 46, S3 45, S4 40. This is above the brief's 20 to 30 because each curve has a plateau shoulder and four to six post-peak load-recovery lobes; denser near the peak and the post-peak softening and recovery, sparser on the elastic rise.
- Estimated uncertainty (stated on the page): about +-0.02 mm (+-0.001 in) in deflection and +-0.03 kN (+-7 lbf) in load on flat segments, from a +-3 px line-centre error on a 3 to 5 px line; on the steep rise (about 14 kN/mm) and the post-peak drops the same +-0.02 mm moves the load by up to +-0.3 kN (+-65 lbf). On the elastic rise S2, S3 and S4 overlap within the line width, so their separate rise points and the stretches hidden under another curve are interpolated and are not independent measurements.
- Representative curves, not raw data: one unidentified specimen per scenario. Parent properties in the paper are the standard minimum values, not measured.

## Peak cross-check against Table 3 (curve peak, lbf; mean and SD from `wu-sheet.json`)
| scenario | curve peak, kN (lbf) | at, mm | Table 3 mean, kN (lbf) | difference | Table 3 SDs |
|---|---|---|---|---|---|
| S1 friction drilled, formed | 5.62 (1263.4) | 0.69 | 5.20 (1169.0) | +94 lbf, +8.1 % | +0.69 |
| S2 friction drilled, cut | 5.27 (1184.7) | 0.65 | 4.86 (1092.6) | +92 lbf, +8.4 % | +0.46 |
| S3 twist drilled, formed | 4.30 (966.7) | 0.60 | 4.35 (977.9) | -11 lbf, -1.1 % | -0.08 |
| S4 twist drilled, cut | 4.15 (933.0) | 0.55 | 3.86 (867.8) | +65 lbf, +7.5 % | +0.59 |

All four are inside one published standard deviation of the mean, and the peak read-off uncertainty (about 7 lbf) is small beside the scatter. Three of four sit 7 to 8 % above the mean, which is a property of the chosen specimens, not evidence of a digitization offset: S3 is below its mean. The page shows this table live from working values. The peaks also give the load ordering S1 > S2 > S3 > S4 of Table 3, and the peak deflections (0.55 to 0.69 mm) are the data a later deflection check would need; none is used by any solver.

## Open
- Raw load-deflection records, measured parent curves, thread profiles and fracture parameters are still unreleased, so the Wu gate in `docs/issue-383-phase-11.md` stays unmet; the curves are shape evidence only.
- The paper says only that loads and deflections were recorded by the calibrated test cell at 2 mm/min crosshead speed; it does not say whether fixture or machine compliance was removed from the deflection, so the curves' deflection axis is not established as pure thread travel.
- Figure 9 of the same paper plots the mean deflection at peak load per scenario (bar chart with error bars); it is not digitized here. It would be an independent check of the 0.55 to 0.69 mm curve peak positions.
- Visual check of the page was done in the in-app browser against a stand-in server that serves the same files and routes (the real server is covered by the Rust tests); the final window was not opened inside the native app.
