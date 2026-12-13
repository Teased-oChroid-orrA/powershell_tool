# pressure_host: the Pressure Vessel workbench as an HTML window

`--gpu-pressure-vessel-html [case]` (and `--selftest [report]`). Decision:
`docs/adr/ADR-035-pressure-vessel-html-window.md`; the inventory (VE-01..49) and what each became:
`docs/pressure-vessel-workbench-redesign.md`. Same pattern as `eccentric_host` (read `bushing_host/AGENTS.md` for the
protocol and the snapshot): `page_host::bridge::Bridge<VesselSession>` over `editor::vessel::VesselSession`,
`html_kit/ui/{panes.js,panes.css,view.js}` for the shell and the 3D picture.

## Map

- `window.rs`: `Spec` (protocol and global `vessel`); a self test works on a scratch case in a temp folder. The 100 ms
  poll applies the line run's wall solve.
- `ui/index.html`, `ui/app.js`: three panes, three steps, 3D vessel | line run switch, stress-plot drawer, report
  dialog, the self test.
- `tests.rs`: `every_inventory_feature_is_reached_through_the_page` (all of VE-01..49 over a real session), `check_page`,
  `VESSEL_DUMP=/path.json ... dump_the_vessel_messages -- --ignored --nocapture` writes the messages for a browser render
  harness and prints open / edit latency.
- The data is `editor/vessel/cards.rs::workbench_data` and `page.rs`; node `editor/vessel/AGENTS.md`.

## Pitfalls

- **The line run's view is a card** (`under`, id `vessel-line-page`), drawn into `#linePage` in the middle while
  `show == "sketch0"`. It is not part of the drawer.
- **A refused value keeps the session's prompt open**; Save, Undo and Redo drop it. A test that types non-numbers must
  press Escape before reading the value back.
- **The wall solve is asynchronous**: a test waits for the "solving walls" chip to go (`settle`).
