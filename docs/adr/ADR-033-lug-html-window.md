# ADR-033: Lug Analysis as an HTML window

Status: accepted 2026-12-08. Follows ADR-030 (the kit) and ADR-031 (Eccentric Bushing).

## Context

Lug Analysis was a native egui window (tree, ribbon, inspector, picture) over `LugSession`, the one backend that owns the
model rows, the analysis job, the mesh test, the case file and the picture of the kernel's nodal field. Taper, Search,
Bushing and Eccentric Bushing are HTML windows over a Rust backend and the shared page kit.

## Decision

- `--gpu-lug-html [case]` is the only Lug UI; the dashboard tile starts it as a process of its own
  (`EditorKind::Lug.own_window()`). The egui window, its tree, ribbon, step bar and the native snapshot test were removed.
- The page is `lug_host/ui/` on the shared `html_kit/ui/{panes.js,panes.css,view.js}`; the snapshot and the bridge are the
  generic `page_host::Bridge<S: Authoring>` already used by Bushing and Eccentric.
- `LugSession::workbench()` builds the `ui::Workbench` (`lug/cards.rs::workbench_data`): input cards, the verdict hero
  with a bar per margin, result cards, the two plots under the picture. The picture is the kernel's field on its mesh
  (`view.js`); before the field arrives, or on the legacy solver, it is the parts with a colour key.
- Shared changes made for the port, backwards compatible: row tooltips (`Authoring::field_hints`, `snap.hints`), and crash
  recovery in `Bridge` (a snapshot of unsaved edits every 30 s, File > Restore recovery snapshot) which the HTML hosts of
  Bushing and Eccentric lacked after their native windows went.

## Consequences

- Reachability of the 56 inventory ids is proved by named tests (`docs/lug-workbench-redesign.md`, "Reachability").
- A Windows job `lug-html-windows.yml` runs `--gpu-lug-html --selftest`.
- A change to the shared page shell must pass the Bushing, Eccentric and Lug window self tests.
