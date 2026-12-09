# ADR-032: Material Lookup as an HTML window

Status: accepted 2026-12-08. Follows ADR-030 (the kit) and ADR-031 (Eccentric).

## Context

Material Lookup was a native egui "page bench" (`editor/materials`, an `Authoring` with a dummy 3-vertex scene) over the
UI-free `MaterialLookupState`. Taper, Search, Bushing and Eccentric are HTML windows. It has no file, no solver and no
3D picture.

## Decision

- `--gpu-materials-html` is the only window; the dashboard tile starts it as a process of its own
  (`EditorKind::Materials.own_window()`). The egui window, `EditorAction::Materials` and the page-bench plumbing it alone
  used were removed.
- The backend is `materials_host::session::MaterialsSession` over the shared `MaterialLookupState`; the bridge is its own
  small module, not `page_host`: `page_host` is the snapshot of an `Authoring` case editor (inputs, undo, a picture), and
  this workbench has none of those, so forcing it through `Authoring` would have kept the dummy scene.
- The ~1,400 result rows are sent once per change of the list and drawn as a window of rows; the rest is one small snapshot.
- Export is a save dialog owned by the window (not a fixed file that is opened in an editor).

## Consequences

- The three other consumers of `toolboxes::material_lookup` (Lug picker, Thread Workbench, FEA Workbench browser) are
  untouched; the report fixes (CSV quoting, E dash) reach the terminal export too.
- Reachability of the 15 inventory ids is proved by `materials_host/tests.rs` (`docs/materials-workbench-redesign.md`).
- A Windows job `materials-html-windows.yml` runs `--gpu-materials-html --selftest`.
