# eccentric_host: the Eccentric Bushing workbench as an HTML window

`--gpu-eccentric-html [case]` (and `--selftest [report]`). Decision: `docs/adr/ADR-031-eccentric-html-window.md`; the
inventory (EC-01..47) and what each became: `docs/eccentric-workbench-redesign.md`. Same pattern and shared parts as
`bushing_host` (read `bushing_host/AGENTS.md` for the protocol and the snapshot): `page_host::bridge::Bridge<EccentricSession>`
over `editor::eccentric::EccentricSession`, `html_kit/ui/{panes.js,panes.css,view.js}` for the shell and the 3D picture.

## Map

- `window.rs`: `Spec` (protocol and global `eccentric`) + `Workbench` over `html_kit::window`; a self test works on a
  scratch case in a temp folder (no Bushing case beside it: the defaults stand), never on the person's files.
- `ui/index.html`, `ui/app.js`: three panes, two steps, one 3D view with a picture switch (inputs picture | solved model),
  colour-by select (the solved model's fields), the interface-pressure drawer, the spin check as the hero, the self test.
- `tests.rs`: bridge tests over a real session, `check_page`; `ec01_...` to `ec42_...` walk the inventory ids through the
  snapshot and the page's messages. Which test proves which id (and the three proved with synthetic results or the
  self test): `docs/eccentric-workbench-redesign.md` "Reachability". A new feature needs an id there and a test.
  Pitfall: a disabled entry's reason is shown by the page (`data-off` toast), never sent back, so a bridge test checks the
  `reason` field, not the status line.
- The data is `gpu_viewer/editor/eccentric/cards.rs::workbench_data` (and `result_cards`, `run_card`, `profile_card`); its
  node is `gpu_viewer/editor/eccentric/AGENTS.md`.

## Pitfalls

- **A solve is 5-15 s on a thread; the page never waits.** `Bridge::tick` (100 ms) polls the session; the self test allows
  180 s (Windows runners are slow). `Cancel` replaces `Analyse` in the header while a run is on.
- **The solved model only exists for the current inputs.** `ShowResult(true)` is disabled with a reason until then; an
  edit sends the picture of the inputs again and the verdict card's tag becomes `stale`.
- **`has_workbench()` is false on purpose**: the native chrome that used it is gone; the page reads `workbench()` directly.
- **The picture of the inputs has its own mesh** (`editor/eccentric/fe.rs`) and is not comparable with the analysis.
