# bushing_host: the Bushing workbench as an HTML window

`--gpu-bushing-html [case]` (and `--selftest [report]`). Decision: `docs/adr/ADR-028-bushing-html-window.md`; pattern
copied from `search_host` (ADR-027) and `taper_host` (ADR-025). Windows uses WebView2, macOS the system WebKit;
elsewhere `run` returns an error and everything but `window.rs` still compiles and is tested. Inventory (54 ids) and
the approved mockup: `docs/bushing-workbench-redesign.md`, `.audit/bushing-workbench-modern-mockup-c.html`.

## Map

- `page_host/` (shared with `eccentric_host`): `model.rs` (`Workbench` + menus + `ValueCard` + status -> JSON `snapshot`;
  reuses `search_host::model::{Actions, dock_item, entry, entries, opt, tone}`; `field_kind` says `number|text|pick|cycle|
  advanced|static`; `typing(action)` maps a page edit to the session's prompt action), `bridge.rs` (`Bridge<S: Authoring>`:
  `tick()` polls the session and returns a `snap` when the JSON changed, `handle(msg)` applies one page message; also
  sends the drawings), `draw.rs` (`scene_message`: 3D scene with `fields`; `sketches_message`: the sketches laid out with
  the REAL `sketch::layout`). Headless; the Bushing tests are `bushing_host/tests.rs` (`Bridge<BushingSession>`).
- `window.rs`: a `Spec` + `Workbench` over `html_kit::window` (ADR-030) (protocol `bushing://`, `window.__bushing.recv`).
- `ui/`: `index.html`, `app.js` (what is specific to Bushing: the views with two sketches, the through-wall drawer, the
  hero verdict, the Ways-to-fix / Cross-checks tabs, the self test). The shell, the renderers and the input handling are
  `html_kit/ui/panes.js` (+ `panes.css`), the 3D picture and sketches `html_kit/ui/view.js`; a page defines the hooks
  `paintCenter`, `paintResults`, `pageClick`, `pageKey`, `pageStep` and the `PAGE` constant. Embedded by `ui.rs`.

## Protocol

Program -> page: `pal`, `init {selftest}`, `snap {...Workbench, g, title, status, fix, menus, valueCard}`.
Page -> program: `ready`, `act {g, i}`, `field {g, i, text}`, `card {index, text}`, `key {key, ctrl, shift}`,
`theme {dark}`, `size {panes:[{w,h}|{}], charW, lineH}` (the room of each drawing and the text size; `{}` = not on
show), `selftest {ok, lines}`.
Drawings, program -> page: `scene {pos,val,tri,n,triangles,range,field,empty,label,keys}` (when the inputs changed the
model), `sketch {panes:[layout|null,..], any}` (layout = `{w,h,scale,title,caption,regions[{p,fill}],strokes[{p,ink,hatch}],
heads[{tip,dir,ink}],labels[{x,y,text,ink}]}`; sent when a sketch or its room changed), `view {name}` (a standard view the
program asked for, lowercase `StandardView`). The snapshot carries `show` (`split|model|sketch0|sketch1`).

## Pitfalls

- **Typing is the session's prompt, replayed as keys** (`Bridge::edit`): Row(Number) -> `TypeValue`, Backspace to clear
  the fresh prompt, the characters, Enter. Do not set a value any other way or undo and validation diverge from the
  native window. The page sends only the number, never the unit text shown in the value ("0.5000 in").
- **Never rebuild an input under the caret.** `paintInputs` and `paintOverlay` skip while a text box has focus and
  repaint on `focusout`; `commit` also repaints after 600 ms in case the program rejected the value and sent no change.
- **The picker's list follows the search as it is typed.** `paintOverlay` keeps the focused row (`patchOverlay`) and replaces
  the rest; returning early while a box has focus freezes the list. A newly opened card puts the caret in its first box.
- **The CV fields are result-card inputs**: `dock()` draws a `number`/`text` field with an action as an edit box in any
  card, and the right-pane tabs are not rebuilt while one has focus.
- **Narrow windows**: below 1100 px the results are a drawer behind `#edgeTab` (below 700 px the inputs behind `#leftTab`);
  the steps open them; `--dtop` (set from the header's height) is where they start. The late `max-width:1100px` block in
  `style.css` supersedes the older stacked layout above it.
- **One action table per snapshot generation** (`TABLES_KEPT` = 8). Never keep an action number past its snapshot.
- **A label starting `! ` marks an input a failing check points at**; the page strips it and flags the row.
- **The right pane is split by card id**: `bushing-verdict` = hero, `bushing-fixes` = Ways to fix tab,
  `bushing-edge-check` + `bushing-quick-fe` = Cross-checks tab, everything else = Results. A renamed card id moves
  its card to the wrong tab silently.
- A disabled entry still takes the click and shows its `reason`.
- Selftest uses a scratch case and `BushingSession::set_library_dir`: it never reads or writes the real libraries.
- **The 3D view needs WebGL2.** Without it the page says so and the drawings and numbers still work. The camera maths
  in `view.js` mirrors the native shader (yaw, then pitch, orthographic); change both together.
- **Sketch text is laid out by the program, measured as `charW * chars`.** The page reports its font in `size`; a
  different font on the page than the one measured makes labels overlap, which the self test checks with `getBBox`.
- `Stroke.hatch` (in `gpu_viewer/sketch.rs`) is read by the page (hatch lines coloured by the containing region) and
  ignored by the egui painter.
