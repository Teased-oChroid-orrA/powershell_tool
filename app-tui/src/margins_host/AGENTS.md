# margins_host: the Margin Summary window

`--gpu-margins-html [file or folder]` (and `--selftest [report]`). Decision and limits:
`docs/adr/ADR-037-margin-summary-window.md`. The window, the runtime choice and the shared page files are `html_kit`
(ADR-030, read `html_kit/AGENTS.md`).

## Map

- `scan.rs`: which files of a file or folder are cases (`Kind::detect`), bounds, sidecars (`*.recovery.json`, `*.fe.json`).
- `session.rs`: the list, the background worker, the change flags, the table order and the page's snapshot.
- `report.rs`: printable HTML and CSV; refuses to write over a `.json`; guards spreadsheet formulas in CSV text cells.
- `bridge.rs`: the page's messages (listed in its header). `window.rs`: dialogs, "Open in <workbench>", the self test.
- `ui/`: the page. `mod.rs::write_samples`: the cases the self test and the tests run.
- What a file says is **not** computed here: `gpu_viewer/editor/rollup.rs` and each workbench's `rollup.rs`.

## Invariants and pitfalls

- **Never write a case file.** `a_folder_lists_its_cases_worst_first_and_writes_nothing` compares every byte.
- **A new workbench with case files** needs a `Kind`, a `Kind::detect` rule keyed on fields only it writes, a `rollup.rs`
  with a test against its own session, and a default file in `editor/rollup/tests.rs`.
- **A change to a workbench's pass rule** must be made in its `rollup.rs` too; the agreement test there is the guard.
