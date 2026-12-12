# lug_host: the Lug Analysis workbench as an HTML window

`--gpu-lug-html [case]` (and `--selftest [report]`). Decision: `docs/adr/ADR-032-lug-html-window.md`; the inventory
(LU-01..56) and what each became: `docs/lug-workbench-redesign.md`. Same pattern and shared parts as `eccentric_host`
(read `eccentric_host/AGENTS.md`, `bushing_host/AGENTS.md` for the protocol): `page_host::bridge::Bridge<LugSession>` over
`editor::lug::LugSession`, `html_kit/ui/{panes.js,panes.css,view.js}` for the shell and the 3D picture.

## Map

- `window.rs`: `Spec` (protocol and global `lug`) + `Workbench` over `html_kit::window`; the self test works on a scratch
  case in a temp folder, never on the person's files.
- `ui/index.html`, `ui/app.js`: three panes (inputs, picture, results), the verdict hero, colour-by legend, plots drawer, help,
  the self test.
- `tests.rs`: bridge tests over a real session; `lu01_...` to `lu51_...` walk the inventory ids through the snapshot and the
  page's messages. A new feature needs an id in the doc and a test here.
- The data is `gpu_viewer/editor/lug/cards.rs::workbench_data` (node: `gpu_viewer/editor/lug/AGENTS.md`).

## Pitfalls

- **The analysis is a few seconds on a thread (release; debug longer); the page never waits.** `Bridge::tick` (100 ms) polls
  the session. The verdict card's tag is `current` or `stale`; Export report is disabled with a reason until current.
- **Card ids must be unique across inputs, results and plots** (the page keys fold state by id): the input card of the
  Bushing section is `lug-bushing`, the result card `lug-bushing-fit`. A test checks it.
- **Failure Strain and Elongation show percent but are typed as fractions** (the model's `format_for_edit`): typing `0.2`
  gives `20.0 %`. Pre-existing; a product decision whether to change.
- **Recovery** is the bridge's (`<case>.recovery.json`), shared with Bushing and Eccentric; Lug's `recovery_json` /
  `restore_recovery` supply the content.
