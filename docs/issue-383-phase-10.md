# Issue 383, Phase 10: next profiling target, travel limit, and data search

2026-11-28. Item 2 remains open. No solver behaviour changed in this phase.

## Qualification run for `94f3cea`
GitHub Actions run 46157211472 finished `success` on macOS, Ubuntu and Windows (`foundations-windows` skipped). This closes the open qualification check recorded in Phase 8. Commit `d914cb5` (Phase 9) has not had its own matrix run.

## Next profiling target: factorisation
After Phase 9 the finest 0.0616-pitch solve (3,392 elements, 13,926 free dofs) spends 12.5 s of 23 s in 617 factorisations (about 20 ms each, sequential below the 8 M-entry 2D parallel threshold) and 8 s in element assembly. Factor size is 1.10 M entries with approximate-minimum-degree ordering; geometric nested dissection gives 2.01 M, so the current ordering is already the better one. Two measurements:

| contact margin (pitch) | finest factor entries | finest factorisations | finest reaction, lbf |
|---|---|---|---|
| 2.0 (production) | 1,097,217 | 617 | 900.563 |
| 0.5 | 1,031,676 | 657 | 900.633 |
| 0.25 | 982,642 | 739 | 900.703 |

A smaller search margin shrinks the factor by only 6-10 % and increases the factorisation count (contact chatter returns), so total time does not fall and the response moves by 0.02 %. Not adopted. Together with Phase 7's chord-reuse trial, factorisation cost per solve is inherent to the mesh fill; the remaining lever is the number of factorisations, and no tried change reduced it without moving results.

## Travel limit after the speedup
Synthetic parent-yield travel of 0.084, 0.098 and 0.112 pitch still stops with `material state failed (inverted element or non-positive stretch)` (93 s, 68 s, 60 s before refusal). The synthetic parent law hardens without limit and the rupture-onset gauge (0.1 equivalent plastic strain, averaged over a fixed 0.3-pitch gauge) stays far below its limit while a root element inverts, so the numerical path reaches a distorted state before any failure criterion fires. This is where material removal or a calibrated regularised failure measure would be needed; neither is qualified. Tolerances and cut limits were not changed. The 0.07-pitch case (passes) and 0.084-pitch case (refused) bound the current numerical envelope.

## Public data search (second sweep)
No new source meets the Item 1 admission gate (specimen-level thread profile, same-condition bolt and parent curves, independent fracture calibration, force-displacement history):

| Source | Result |
|---|---|
| Sandia, Antoun et al., [OSTI 1118402](https://www.osti.gov/servlets/purl/1118402) (slides, read in full) | 13 in diameter, 10 TPI ACME-type linear threads in 7050-T74 / 7075-T651 aluminium, 0.04 and 0.08 in thread heights; DIC and axial/transverse displacement measured; Sierra Adagio plane-strain model with element deletion. No loads or curves published; the authors call the crack-opening strain a best guess with no experimental evidence. Not Unified, not tapped, no data. |
| NASA/TM-2017-219475 | Calculated design tables (screened Phase 1), not tests. |
| Southampton (Shaheen et al.) and NTNU (Grimsmo) bolt-and-nut stripping | Nut, not a tapped parent; same limit as Phase 4. |
| Zenodo/Mendeley/figshare search for tapped-hole pull-out | Nothing found. |

## What would close Item 1 (data request)
A physical series cannot be inferred from public sources. The minimum specimen set for the 1/4-28 geometry, to be commissioned or obtained from the owner:
1. Parent coupons cut from the same bar as the tapped blocks (at least 3), tensile-tested to fracture with local strain measurement, giving true stress-plastic strain to necking and a fracture strain with a stated triaxiality (a notched coupon or two for the calibration).
2. The same for the bolt lot (or use hardened ground rod when the bolt is meant to stay elastic).
3. Five or more tapped blocks per engagement length (for example 0.5, 1.0, 1.5 turns of effective engagement), each with measured major, minor and pitch diameter, and a thread-profile section or optical profile of at least two turns.
4. Pull-out in displacement control with a fixture reaction at the parent, force-displacement recorded at at least 10 Hz, failure mode recorded (parent strip, bolt thread, bolt tension), residual thread distortion photographed.
5. Hold out at least two specimens per condition from any tuning; set acceptance bands from the measured scatter before comparing.
The editable Evidence page already stores such tables as published/working pairs.

## Open items, status
- Zhang 2026 stiffness and designation inconsistency (projectmem #0198): source-internal; cannot be fixed without the authors. Remains blocked; the data stay as bounded comparison only.
- Yielding three-mesh gate (#0195): passes to 0.07 pitch; refused beyond (above). Open by design until a calibrated failure measure exists.
- Elastic runtime (#0197): chord-reuse and margin trials negative; Phase 9 removed the dominant waste. Remaining cost is inherent factorisation per Newton iteration.
- Capacity qualification (#0188; #383 items 1-5): blocked on the physical data above.
