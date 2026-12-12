# preload_host: the Preload Analysis workbench as an HTML window

`--gpu-preload-html [case]` (and `--selftest [report]`). Decision: `docs/adr/ADR-034-preload-html-window.md`; the inventory
(PR-01..56) and what each became: `docs/preload-workbench-redesign.md`. Same pattern as `eccentric_host` (read
`bushing_host/AGENTS.md` for the protocol and the snapshot): `page_host::bridge::Bridge<PreloadSession>` over
`editor::preload::PreloadSession`, `html_kit/ui/{panes.js,panes.css,view.js}` for the shell and the 3D picture.

## Map

- `window.rs`: `Spec` (protocol and global `preload`); a self test works on a scratch case in a temp folder.
- `ui/index.html`, `ui/app.js`: three panes, three steps, 3D joint | section switch, joint-curves drawer, report dialog,
  the self test.
- `tests.rs`: bridge tests over a real session, inventory ids named beside the asserts.
  `PRELOAD_DUMP=/path.json ... dump_the_preload_messages -- --ignored --nocapture` writes the messages for a browser
  render harness and prints open / edit latency.
- The data is `editor/preload/cards.rs::workbench_data` and `section.rs`; node `editor/preload/AGENTS.md`.

## Pitfalls

- **Drawings need the page's pane size.** No `size` message, no section: a harness or test must send one.
- **The member FE runs on a thread** (400 ms after the joint stops changing); the page never waits. The scene is in part
  codes until the answer for exactly this joint arrives.
- **The members are see-through** through `Authoring::translucent`: the shank and cut faces come first in the scene, the
  member surfaces last.
