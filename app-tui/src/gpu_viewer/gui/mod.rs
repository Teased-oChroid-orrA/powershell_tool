//! The window chrome, built with egui (ADR-017): a thin top bar (menu, step strip, search, theme), a
//! contextual tool pill floating over the model, the feature tree and the property manager docked on the
//! sides, a status bar, the command palette (Ctrl/Cmd+K) and right-click menus. The model fills the space
//! between the docks; `Gui::viewport_px` is where the window draws it.
//!
//! The front end only reads what the editor and the viewer expose (`Authoring::tree/properties/ribbon/menus`,
//! `menus::bar`) and reports clicks as `Outcome`s; availability rules stay with the model that owns them.
mod dashboard;
mod dashboard_glyphs;
mod document;
mod nav_bar;
#[cfg(test)]
mod frame_cost;
mod page;
mod page_layout;
mod panels;
pub mod theme;
mod workbench;
pub mod theme_library;
pub use dashboard::DashEvent;

use super::{
    controller::{Command, Panel, UiAction, Visible},
    display::Background,
    editor::{adapt::Adapt, authoring::StepState, bushing::BushingAct, session::EditorAction},
    menu::{palette_entries, Entry, Item, Outcome},
    menus::{self, MenuContext},
    results::GuiInput,
    ui::RibbonTab,
};
use egui::{Align, Align2, Color32, Id, Layout, Order, Pos2, Rect, Vec2};
use std::collections::{HashMap, HashSet};
use theme::Palette;

/// A pixel rectangle in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PxRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
impl PxRect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < (self.x + self.w) as f64
            && y < (self.y + self.h) as f64
    }
}

#[derive(Default)]
struct PaletteState {
    query: String,
    item: usize,
    /// Focus the text field on the next frame (just opened).
    fresh: bool,
}

/// A list of entries floating at a point (right-click menu, applicable supports of a clicked entity).
struct Floating {
    at: Pos2,
    items: Vec<Item>,
}

/// What a workbench's page keeps while another one is shown in the window (`Gui::park_page`).
pub(crate) struct PageState {
    tab: usize,
    shade_intensity: f32,
    thread_key_open: bool,
    dock_visible: [bool; 2],
    collapsed: HashSet<u32>,
    drawer: Option<workbench::Drawer>,
    inspector_dismissed: Option<String>,
    tree_user: Option<bool>,
    prev_steps: HashMap<String, StepState>,
    done_at: HashMap<String, f64>,
    last_focus_step: Option<&'static str>,
    doc: document::DocState,
}

pub struct Gui {
    ctx: egui::Context,
    pub visible: Visible,
    pub confirm_close: bool,
    tab: usize,
    shade_intensity: f32,
    thread_key_open: bool,
    dock_visible: [bool; 2],
    collapsed: HashSet<u32>,
    palette: Option<PaletteState>,
    floating: Option<Floating>,
    /// The custom background colour panel is open.
    bg_picker: bool,
    /// Where the last right-click menu opened (the value card appears beside it) and the title of the card shown.
    menu_at: Option<Pos2>,
    card_key: Option<String>,
    /// Where the folded feature tree's chip was drawn this frame (the tool pill keeps clear of it).
    chip_rect: Option<Rect>,
    /// Where the floating list was drawn last frame (points).
    floating_rect: Option<Rect>,
    hint: Option<String>,
    viewport: Option<Rect>,
    /// What the docks leave: the viewport plus the inspector's column. The movable key and legend may be dragged
    /// anywhere in it (beside or below the inspector's cards), not only over the model.
    room: Option<Rect>,
    /// The corner the unmoved key / result legend was started in this run (its pivot, so the panel hugs that corner
    /// whatever its measured size); `None` until it is first shown, or when it was restored from a stored position.
    legend_corner: [Option<(Corner, Pos2)>; 2],
    /// Interactive controls of the last frame by label, in points (tests click them).
    targets: Vec<(String, Rect)>,
    /// The row under the pointer that previews its effect this frame, and the one that did last frame.
    hover_now: Option<(
        crate::gpu_viewer::controller::UiAction,
        crate::gpu_viewer::controller::UiAction,
    )>,
    hover_prev: Option<(
        crate::gpu_viewer::controller::UiAction,
        crate::gpu_viewer::controller::UiAction,
    )>,
    /// What the layout has learned from use (ADR-018); decides orders, collapsed cards and the tree's default.
    adapt: Adapt,
    /// Cards the person opened or folded this session (overrides what was learned).
    card_open: HashMap<String, bool>,
    /// Narrow windows: the workbench pane currently open as a drawer over the views (`workbench::Drawer`).
    drawer: Option<workbench::Drawer>,
    /// The inspector was closed for this selection (its cards' ids and titles); it returns when they change.
    inspector_dismissed: Option<String>,
    inspector_pinned: bool,
    /// The person opened or folded the tree; `None` follows what was learned.
    tree_user: Option<bool>,
    /// A right click on a tree row: select it now, open its menu next frame.
    pending_tree_menu: Option<(Pos2, u32)>,
    /// Last known state of each step, and when it became done (egui time).
    prev_steps: HashMap<String, StepState>,
    done_at: HashMap<String, f64>,
    /// The step the person is probably about to take, drawn as a ring on its chip.
    nudge: Option<String>,
    now: f64,
    /// Where the tool pill is this frame; the inspector sits below it instead of covering its buttons.
    pill_rect: Option<Rect>,
    /// The step the selection last belonged to (a change brings that step's tools).
    last_focus_step: Option<&'static str>,
    /// Search navigation width in points; mirrors egui's panel state so frame layout cannot reset a drag.
    search_sidebar_width: f32,
    /// Search sidebar can be hidden without losing its width or recent-search state.
    search_sidebar_visible: bool,
    /// The Search command menu currently shown in its focused modal.
    search_menu_open: Option<String>,
    /// Scroll and selection memory of a bench's page (`Authoring::document`).
    doc: document::DocState,
    /// The dashboard window's nav strip (ADR-024), set before each frame; `None` when there is none to draw.
    nav: Option<crate::gpu_viewer::nav::NavStrip>,
    switcher: Option<nav_bar::SwitcherState>,
}

impl Default for Gui {
    fn default() -> Self {
        Self::new()
    }
}

impl Gui {
    pub fn new() -> Self {
        let ctx = egui::Context::default();
        theme::load_saved_choice();
        theme::install(&ctx);
        // Dark until the first frame's circadian tick sets light or dark from the hour (`theme::tick`).
        ctx.set_theme(egui::Theme::Dark);
        Self {
            ctx,
            visible: Visible::default(),
            confirm_close: false,
            tab: 0,
            shade_intensity: 1.0,
            thread_key_open: false,
            dock_visible: [true; 2],
            collapsed: HashSet::new(),
            palette: None,
            floating: None,
            bg_picker: false,
            menu_at: None,
            card_key: None,
            chip_rect: None,
            floating_rect: None,
            hint: None,
            viewport: None,
            room: None,
            legend_corner: [None; 2],
            targets: Vec::new(),
            hover_now: None,
            hover_prev: None,
            adapt: Adapt::in_memory(),
            card_open: HashMap::new(),
            drawer: None,
            inspector_dismissed: None,
            inspector_pinned: false,
            tree_user: None,
            pending_tree_menu: None,
            prev_steps: HashMap::new(),
            done_at: HashMap::new(),
            nudge: None,
            now: 0.0,
            pill_rect: None,
            last_focus_step: None,
            search_sidebar_width: 224.0,
            search_sidebar_visible: true,
            search_menu_open: None,
            doc: document::DocState::default(),
            nav: None,
            switcher: None,
        }
    }

    /// Forget the transient state of the page that was shown (tab, popups, drawers, page scroll) when another
    /// workbench or the dashboard takes the window. What was learned about the layout stays.
    pub fn reset_page(&mut self) {
        self.confirm_close = false;
        self.tab = 0;
        self.thread_key_open = false;
        self.dock_visible = [true; 2];
        self.collapsed.clear();
        self.palette = None;
        self.floating = None;
        self.bg_picker = false;
        self.menu_at = None;
        self.card_key = None;
        self.drawer = None;
        self.inspector_dismissed = None;
        self.tree_user = None;
        self.pending_tree_menu = None;
        self.prev_steps.clear();
        self.done_at.clear();
        self.nudge = None;
        self.last_focus_step = None;
        self.search_menu_open = None;
        self.doc = document::DocState::default();
        self.switcher = None;
    }

    /// The selected tab (tests check that a page gets it back).
    #[cfg(test)]
    pub(crate) fn tab_index(&self) -> usize {
        self.tab
    }

    /// Take what the page shown keeps for when its workbench is shown again (selected tab, folded cards, scroll and
    /// selection of a page, step tracking), then forget the rest as `reset_page` does.
    pub(crate) fn park_page(&mut self) -> PageState {
        self.doc.settle();
        let state = PageState {
            tab: self.tab,
            shade_intensity: self.shade_intensity,
            thread_key_open: self.thread_key_open,
            dock_visible: self.dock_visible,
            collapsed: std::mem::take(&mut self.collapsed),
            drawer: self.drawer.take(),
            inspector_dismissed: self.inspector_dismissed.take(),
            tree_user: self.tree_user.take(),
            prev_steps: std::mem::take(&mut self.prev_steps),
            done_at: std::mem::take(&mut self.done_at),
            last_focus_step: self.last_focus_step.take(),
            doc: std::mem::take(&mut self.doc),
        };
        self.reset_page();
        state
    }
    /// Give a workbench's page back what `park_page` took (after `reset_page` cleared the previous page).
    pub(crate) fn restore_page(&mut self, s: PageState) {
        self.tab = s.tab;
        self.shade_intensity = s.shade_intensity;
        self.thread_key_open = s.thread_key_open;
        self.dock_visible = s.dock_visible;
        self.collapsed = s.collapsed;
        self.drawer = s.drawer;
        self.inspector_dismissed = s.inspector_dismissed;
        self.tree_user = s.tree_user;
        self.prev_steps = s.prev_steps;
        self.done_at = s.done_at;
        self.last_focus_step = s.last_focus_step;
        self.doc = s.doc;
    }

    /// Keep what the layout learns between sessions (`<app data>/fea-editor/layout`).
    pub fn attach_layout_store(&mut self) {
        if let Some(dir) = Adapt::default_location() {
            self.adapt = Adapt::load(&dir);
        }
    }
    /// As `attach_layout_store`, in `dir` (tests).
    pub fn attach_layout_dir(&mut self, dir: &std::path::Path) {
        self.adapt = Adapt::load(dir);
    }
    pub fn flush_layout(&mut self) {
        self.adapt.flush();
    }
    pub fn adapt_enabled(&self) -> bool {
        self.adapt.enabled
    }
    pub fn set_adaptive(&mut self, on: bool) {
        self.adapt.enabled = on;
    }
    pub fn reset_layout(&mut self) {
        self.adapt.reset();
        self.card_open.clear();
        self.tree_user = None;
    }
    pub fn adapt_summary(&self) -> String {
        self.adapt.summary()
    }
    /// Open the tree when it is a rail, fold it when it is open.
    pub fn toggle_tree_open(&mut self) {
        let open = self
            .tree_user
            .unwrap_or_else(|| self.adapt.tree_open_by_default());
        self.tree_user = Some(!open);
    }
    pub(crate) fn tree_is_open(&self) -> bool {
        self.tree_user
            .unwrap_or_else(|| self.adapt.tree_open_by_default())
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }
    pub fn shade_intensity(&self) -> f32 { self.shade_intensity }
    pub fn toggle(&mut self, panel: Panel) {
        match panel {
            Panel::Ribbon => self.visible.ribbon = !self.visible.ribbon,
            Panel::Tree => self.visible.tree = !self.visible.tree,
            Panel::Properties => self.visible.properties = !self.visible.properties,
            Panel::Status => self.visible.status = !self.visible.status,
        }
    }
    pub fn toggle_background_picker(&mut self) {
        self.bg_picker = !self.bg_picker;
    }
    pub fn background_picker_open(&self) -> bool {
        self.bg_picker
    }
    pub fn open_palette(&mut self) {
        self.palette = Some(PaletteState {
            fresh: true,
            ..Default::default()
        });
        self.floating = None;
    }
    /// Show `items` at a window pixel (right click, or the list a click on the model asked for).
    pub fn open_context(&mut self, at_px: (f64, f64), items: Vec<Item>) {
        let ppp = self.ctx.pixels_per_point().max(0.1);
        let at = Pos2::new(at_px.0 as f32 / ppp, at_px.1 as f32 / ppp);
        self.menu_at = Some(at);
        self.floating = Some(Floating { at, items });
        self.palette = None;
    }
    /// Close whatever floats (palette, context list); true when something was open.
    pub fn close_floating(&mut self) -> bool {
        self.palette.take().is_some()
            | self.switcher.take().is_some()
            | self.floating.take().is_some()
            | self.doc.open.take().is_some()
    }
    pub fn floating_open(&self) -> bool {
        self.palette.is_some() || self.switcher.is_some() || self.floating.is_some()
    }
    /// A text field owns the keyboard (the palette's query).
    pub fn wants_keyboard(&self) -> bool {
        self.palette.is_some() || self.switcher.is_some() || self.ctx.egui_wants_keyboard_input()
    }
    pub fn wants_pointer(&self) -> bool {
        self.ctx.egui_wants_pointer_input()
    }
    /// Background colour of the viewport for the theme in use (sRGB).
    pub fn background_rgb(&self) -> [u8; 3] {
        let c = theme::current(&self.ctx).bg;
        [c.r(), c.g(), c.b()]
    }
    /// The rectangle the model is drawn into, in window pixels (the whole window before the first frame).
    pub fn viewport_px(&self, window: (u32, u32)) -> PxRect {
        let ppp = self.ctx.pixels_per_point();
        match self.viewport {
            Some(r) => {
                let (x, y) = (
                    (r.min.x * ppp).round().max(0.0) as u32,
                    (r.min.y * ppp).round().max(0.0) as u32,
                );
                let w = ((r.max.x * ppp).round() as u32)
                    .saturating_sub(x)
                    .min(window.0.saturating_sub(x))
                    .max(1);
                let h = ((r.max.y * ppp).round() as u32)
                    .saturating_sub(y)
                    .min(window.1.saturating_sub(y))
                    .max(1);
                PxRect { x, y, w, h }
            }
            None => PxRect {
                x: 0,
                y: 0,
                w: window.0,
                h: window.1,
            },
        }
    }
    /// Centre (window pixels) of the first control of the last frame whose label starts with `prefix`.
    #[cfg(test)]
    pub(crate) fn find_target(&self, prefix: &str) -> Option<(f64, f64)> {
        let ppp = self.ctx.pixels_per_point();
        let (_, r) = self.targets.iter().find(|(l, _)| l.starts_with(prefix))?;
        Some(((r.center().x * ppp) as f64, (r.center().y * ppp) as f64))
    }
    /// Centre (window pixels) of the first control whose label is exactly `label` after the one labelled `after`.
    #[cfg(test)]
    pub(crate) fn find_target_after(&self, after: &str, label: &str) -> Option<(f64, f64)> {
        let ppp = self.ctx.pixels_per_point();
        let (_, r) = self
            .targets
            .iter()
            .skip_while(|(l, _)| l != after)
            .find(|(l, _)| l == label)?;
        Some(((r.center().x * ppp) as f64, (r.center().y * ppp) as f64))
    }
    #[cfg(test)]
    pub(crate) fn target_labels(&self) -> Vec<String> {
        self.targets.iter().map(|(l, _)| l.clone()).collect()
    }
    #[cfg(test)]
    pub(crate) fn adapt_mut(&mut self) -> &mut Adapt {
        &mut self.adapt
    }
    #[cfg(test)]
    pub(crate) fn card_open(&self, id: &str) -> Option<bool> {
        self.card_open.get(id).copied()
    }
    /// Opens a workbench pane as a drawer (narrow windows; snapshots).
    #[cfg(test)]
    pub(crate) fn open_drawer(&mut self, results: bool) {
        self.drawer = Some(if results { workbench::Drawer::Results } else { workbench::Drawer::Inputs });
    }

    #[cfg(test)]
    pub(crate) fn set_card_open(&mut self, id: &str, open: bool) {
        self.card_open.insert(id.into(), open);
    }
    #[cfg(test)]
    pub(crate) fn nudge(&self) -> Option<&str> {
        self.nudge.as_deref()
    }
    /// Open a page popover by its key (a panel's label, `help:<input id>`), as a click would.
    #[cfg(test)]
    pub(crate) fn open_doc_popover(&mut self, key: &str) {
        self.doc.open = Some(key.to_string());
    }
    #[cfg(test)]
    pub(crate) fn palette_open(&self) -> bool {
        self.palette.is_some()
    }
    /// Count and widest width (points) of the controls drawn inside `area`.
    #[cfg(test)]
    pub(crate) fn target_rects_inside(&self, area: Rect) -> (usize, f32) {
        let inside: Vec<&Rect> = self
            .targets
            .iter()
            .map(|(_, r)| r)
            .filter(|r| area.contains_rect(**r))
            .collect();
        (
            inside.len(),
            inside.iter().map(|r| r.width()).fold(0.0, f32::max),
        )
    }
    #[cfg(test)]
    pub(crate) fn chip_rect(&self) -> Option<Rect> {
        self.chip_rect
    }
    #[cfg(test)]
    pub(crate) fn pill_rect(&self) -> Option<Rect> {
        self.pill_rect
    }
    #[cfg(test)]
    pub(crate) fn floating_rect(&self) -> Option<Rect> {
        self.floating_rect
    }
    #[cfg(test)]
    pub(crate) fn context_open(&self) -> bool {
        self.floating.is_some()
    }
    #[cfg(test)]
    pub(crate) fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    /// Run one frame: build the chrome from `input`, return what egui must paint and the clicks.
    pub fn run(
        &mut self,
        raw: egui::RawInput,
        input: &GuiInput,
    ) -> (egui::FullOutput, Vec<Outcome>) {
        let ctx = self.ctx.clone();
        let mut out = Vec::new();
        self.targets.clear();
        self.hover_now = None;
        let mut hint = None;
        let full = ctx.run_ui(raw, |ui| self.build(ui, input, &mut out, &mut hint));
        self.hint = hint;
        // A previewing row: `on` when the pointer arrives (or moves to another such row), `off` when it leaves them all.
        let now = self.hover_now.take();
        if now != self.hover_prev {
            match (&now, &self.hover_prev) {
                (Some((on, _)), _) => out.push(Outcome::Action(*on)),
                (None, Some((_, off))) => out.push(Outcome::Action(*off)),
                (None, None) => {}
            }
            self.hover_prev = now;
        }
        if out.iter().any(|event| matches!(event, Outcome::Action(UiAction::Editor(EditorAction::Bushing(BushingAct::ShowFixes(_) | BushingAct::AllFixes))))) {
            self.card_open.insert("bushing-fixes".into(), true);
        }
        (full, out)
    }

    fn build(
        &mut self,
        ui: &mut egui::Ui,
        input: &GuiInput,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
    ) {
        theme::tick(ui.ctx());
        let p = theme::current(ui.ctx());
        self.now = ui.ctx().input(|i| i.time);
        self.pill_rect = None;
        self.chip_rect = None;
        out.extend(self.nav_ui(ui, &p).into_iter().map(|a| Outcome::Action(UiAction::Nav(a))));
        let mctx = MenuContext {
            view: input.view,
            scene: input.scene(),
            results: if input.editor.is_some() {
                1
            } else {
                input.scenes.len()
            },
            editor: input.editor,
            visible: self.visible,
            adaptive: self.adapt.enabled,
        };
        let menus = menus::bar(&mctx);
        let tabs = menus::ribbon(&mctx);
        self.tab = self.tab.min(tabs.len().saturating_sub(1));
        // A right click on a tree row selected it last frame; its menu is built from the selected state.
        if let Some((at, node)) = self.pending_tree_menu.take() {
            let items = input.editor.map(|e| e.tree_menu(node)).unwrap_or_default();
            if !items.is_empty() {
                self.menu_at = Some(at);
                self.floating = Some(Floating { at, items });
                self.palette = None;
            }
        }
        // A right click on a page row selected it last frame; its menu is the selection's.
        if let Some(at) = self.doc.pending_menu.take() {
            let items = input.editor.map(|e| e.context_menu()).unwrap_or_default();
            if !items.is_empty() {
                self.menu_at = Some(at);
                self.floating = Some(Floating { at, items });
                self.palette = None;
            }
        }
        self.track_steps(input, &tabs);
        // Selecting something in the tree brings the tools of the step it belongs to.
        let focus = input.editor.and_then(|e| e.focus_step());
        if focus != self.last_focus_step {
            self.last_focus_step = focus;
            if let Some(i) = focus.and_then(|f| tabs.iter().position(|t| t.title == f)) {
                self.tab = i;
            }
        }

        let mut wb = input.editor.and_then(|e| e.workbench());
        if let Some(wb) = &mut wb {
            for entry in &mut wb.switches {
                if matches!(entry.action, UiAction::Command(Command::ToggleMesh)) {
                    entry.checked = Some(input.view.show_mesh);
                }
            }
        }
        let document = input.editor.and_then(|e| e.document());
        let is_search_page = document.as_ref().is_some_and(|d| d.sidebar.is_some());
        let sidebar = document.as_ref().and_then(|d| d.sidebar.as_ref());
        if is_search_page {
            ui.painter().rect_filled(ui.available_rect_before_wrap(), 0.0, p.bg);
            if self.search_sidebar_visible {
                if let Some(sidebar) = sidebar {
                    self.search_sidebar(ui, sidebar, &p, out, hint);
                }
            }
            if let Some(sidebar) = sidebar {
                self.search_top_bar(ui, &menus, sidebar, &p, out, hint);
            }
            self.search_status_bar(ui, input, &p);
        } else {
            self.top_bar(ui, input, &menus, &tabs, wb.as_ref(), &p, out, hint);
            if self.visible.status {
                self.status_bar(ui, input, &p, out, hint);
            }
        }
        if let Some(wb) = &wb {
            self.workbench(ui, wb, &p, out, hint);
            self.floating_list(ui.ctx(), &p, out, hint);
            if wb.dialog.is_none() && !matches!(wb.show, crate::gpu_viewer::ui::WorkbenchView::Sketch(_)) {
                // What the editor drew on the model (a load arrow, a pin disc, dimension captions) belongs to the views.
                self.model_labels(ui.ctx(), input, &p);
                self.contour_legend(ui.ctx(), input, &p, out);
            }
            self.value_card(ui.ctx(), input, &p, out, hint);
            self.background_picker(ui.ctx(), input.view.background, &p, out);
            self.palette_window(ui.ctx(), &menus, &p, out);
            self.confirm_close_modal(ui.ctx(), out);
            if let Some(dialog) = &wb.dialog {
                self.workbench_dialog(ui.ctx(), dialog, &p, out, hint);
            }
            self.adapt.frame_end();
            return;
        }
        let precision = document.as_ref().is_some_and(|d| d.precision.is_some());
        let tree_open = self.tree_is_open();
        if !is_search_page && self.visible.tree && tree_open && !precision {
            self.tree_panel(ui, input, &p, out);
        }
        // What the panels leave is the model's viewport, less the room the inspector's cards take when they are shown
        // (the model is never drawn under them). It is deliberately not a CentralPanel: that would use the space up, and
        // egui would then count the pointer over the model as being over the interface.
        // A page bench (Search) has no docks: its options open as popovers from its own bar.
        let page = input.editor.is_some_and(|e| e.has_document());
        let plan = if self.visible.properties && !page {
            self.inspector_plan(input, &tabs)
        } else {
            None
        };
        let mut free = ui.available_rect_before_wrap();
        if is_search_page {
            ui.painter().rect_filled(free, 0.0, p.bg);
        }
        self.room = Some(free);
        if plan.is_some() {
            free.max.x = (free.max.x - panels::INSPECTOR_WIDTH - 36.0).max(free.min.x + 240.0);
        }
        self.viewport = Some(free);
        if !is_search_page && self.visible.tree && !tree_open && !precision {
            self.tree_chip(ui.ctx(), &p);
        }
        if self.visible.ribbon && !page {
            self.tool_pill(ui.ctx(), &tabs, &p, out, hint);
        }
        if let Some(plan) = &plan {
            self.inspector(ui.ctx(), plan, &p, out);
        }
        // A bench without a model draws its page in the model's place, below the tool pill.
        if let Some(doc) = document {
            let top = if is_search_page {
                free.top()
            } else {
                self.pill_rect
                    .map_or(free.top() + 8.0, |r| r.bottom() + 8.0)
                    .clamp(free.top(), free.bottom())
            };
            self.doc.layout = if is_search_page {
                super::display::PageLayout::default()
            } else {
                input.view.page_layout.unwrap_or_default()
            };
            let area = if is_search_page {
                Rect::from_min_max(
                    Pos2::new(free.left() + 34.0, top),
                    Pos2::new(free.right() - 34.0, free.bottom() - 18.0),
                )
            } else {
                Rect::from_min_max(Pos2::new(free.left(), top), free.max)
            };
            self.document(ui, area, &doc, &p, out, hint);
        }
        if let Some(ed) = input.editor {
            let items = ed.page();
            if !items.is_empty() {
                let top = self.pill_rect.map_or(free.top() + 8.0, |r| r.bottom() + 8.0).clamp(free.top(), free.bottom());
                self.page_over_model(ui, Rect::from_min_max(Pos2::new(free.left(), top), free.max), &items, &p, out);
            }
        }
        self.model_labels(ui.ctx(), input, &p);
        self.start_card(ui.ctx(), input, &p, out, hint);
        self.selection_box(ui.ctx(), input, &p);
        self.floating_list(ui.ctx(), &p, out, hint);
        // A page over the viewport hides the model, and with it the colour legend.
        if !input.editor.is_some_and(|e| !e.page().is_empty()) {
            self.contour_legend(ui.ctx(), input, &p, out);
        }
        self.value_card(ui.ctx(), input, &p, out, hint);
        self.background_picker(ui.ctx(), input.view.background, &p, out);
        self.palette_window(ui.ctx(), &menus, &p, out);
        self.confirm_close_modal(ui.ctx(), out);
        self.adapt.frame_end();
    }

    /// Unsaved changes when the window is closing: save, discard or keep editing.
    fn confirm_close_modal(&mut self, ctx: &egui::Context, out: &mut Vec<Outcome>) {
        if self.confirm_close {
            egui::Modal::new(Id::new("confirm-close")).show(ctx, |ui| {
                ui.heading("Save changes before closing?");
                ui.label("Your model has unsaved changes.");
                ui.horizontal(|ui| {
                    for (label, action) in [
                        ("Save and close", UiAction::SaveAndClose),
                        ("Discard changes", UiAction::DiscardAndClose),
                        ("Keep editing", UiAction::CancelClose),
                    ] {
                        let r = ui.button(label);
                        self.targets.push((label.into(), r.rect));
                        if r.clicked() {
                            out.push(Outcome::Action(action));
                        }
                    }
                });
            });
        }
    }

    /// Watch the steps: a finished step either moves on to the one this person usually takes next (once that is a
    /// clear habit) or marks it with a ring; going to another step soon after one finished teaches the habit.
    fn track_steps(&mut self, input: &GuiInput, tabs: &[RibbonTab]) {
        let Some(ed) = input.editor else { return };
        let active = tabs.get(self.tab).map(|t| t.title.clone());
        for (i, t) in tabs.iter().enumerate() {
            let Some(now) = ed.step_state(&t.title) else {
                continue;
            };
            let before = self.prev_steps.insert(t.title.clone(), now);
            if before == Some(StepState::Todo) && now == StepState::Done {
                self.done_at.insert(t.title.clone(), self.now);
                if active.as_deref() == Some(t.title.as_str()) {
                    let following = tabs
                        .iter()
                        .skip(i + 1)
                        .find(|n| ed.step_state(&n.title) == Some(StepState::Todo))
                        .map(|n| n.title.clone());
                    match self.adapt.predicted_next(&t.title) {
                        Some((next, _)) if tabs.iter().any(|n| n.title == next) => {
                            self.tab = tabs
                                .iter()
                                .position(|n| n.title == next)
                                .unwrap_or(self.tab);
                            self.nudge = None;
                        }
                        _ => self.nudge = following,
                    }
                }
            }
        }
    }

    /// The person chose step `to` (index into `tabs`).
    pub(super) fn select_tab(&mut self, to: usize, tabs: &[RibbonTab]) {
        let (Some(from), Some(next)) = (tabs.get(self.tab), tabs.get(to)) else {
            return;
        };
        if from.title != next.title
            && self
                .done_at
                .get(&from.title)
                .is_some_and(|t| self.now - t < 90.0)
        {
            self.adapt.step_taken(&from.title, &next.title);
        }
        if self.nudge.as_deref() == Some(next.title.as_str()) {
            self.nudge = None;
        }
        self.tab = to;
    }

    /// Dimension values and constraint glyphs the editor placed on the model, clipped to the viewport.
    fn model_labels(&self, ctx: &egui::Context, input: &GuiInput, p: &Palette) {
        use crate::gpu_viewer::editor::authoring::OverlayKind;
        let Some(vp) = self.viewport else { return };
        if input.overlay.is_empty() {
            return;
        }
        let ppp = ctx.pixels_per_point();
        let painter = ctx
            .layer_painter(egui::LayerId::new(Order::Middle, Id::new("model-labels")))
            .with_clip_rect(vp);
        // Supports and loads sit under the docks, the tool pill and every card: a glyph is part of the model, not of the chrome.
        let back = ctx
            .layer_painter(egui::LayerId::new(Order::Background, Id::new("bc-glyphs")))
            .with_clip_rect(vp);
        let inner = vp.shrink(6.0);
        let clamp_in = |r: Rect| -> Rect {
            let d = Vec2::new(
                (inner.left() - r.left()).max(0.0) - (r.right() - inner.right()).max(0.0),
                (inner.top() - r.top()).max(0.0) - (r.bottom() - inner.bottom()).max(0.0),
            );
            r.translate(d)
        };
        // The window's viewport pixels are physical; egui draws in points.
        let origin = vp.min;
        for o in input.overlay {
            let at = Pos2::new(origin.x + o.px[0] / ppp, origin.y + o.px[1] / ppp);
            match o.kind {
                OverlayKind::Dimension => {
                    let galley = painter.layout_no_wrap(
                        o.text.clone(),
                        egui::FontId::monospace(12.0),
                        p.text,
                    );
                    let rect = Rect::from_center_size(at, galley.size() + Vec2::new(10.0, 4.0));
                    painter.rect(
                        rect,
                        4.0,
                        with_alpha(p.panel, 235),
                        egui::Stroke::new(1.0, p.accent),
                        egui::StrokeKind::Inside,
                    );
                    painter.galley(rect.center() - galley.size() / 2.0, galley, p.text);
                }
                OverlayKind::Load => {
                    let Some(tip) = o.tip else { continue };
                    let tip = Pos2::new(origin.x + tip[0] / ppp, origin.y + tip[1] / ppp);
                    let [kr, kg, kb] = input.view.key_colours[2];
                    let col = Color32::from_rgb(kr, kg, kb);
                    let dir = (tip - at).normalized();
                    let side = Vec2::new(-dir.y, dir.x);
                    back.line_segment([at, tip], egui::Stroke::new(2.5, col));
                    back.add(egui::Shape::convex_polygon(
                        vec![
                            tip,
                            tip - dir * 11.0 + side * 5.0,
                            tip - dir * 11.0 - side * 5.0,
                        ],
                        col,
                        egui::Stroke::NONE,
                    ));
                    let galley =
                        back.layout_no_wrap(o.text.clone(), egui::FontId::monospace(11.0), p.text);
                    let rect = clamp_in(Rect::from_center_size(
                        at - dir * 10.0,
                        galley.size() + Vec2::new(8.0, 3.0),
                    ));
                    back.rect(
                        rect,
                        3.0,
                        with_alpha(p.panel, 225),
                        egui::Stroke::new(1.0, col),
                        egui::StrokeKind::Inside,
                    );
                    back.galley(rect.center() - galley.size() / 2.0, galley, p.text);
                }
                OverlayKind::Disc => {
                    let Some(tip) = o.tip else { continue };
                    let tip = Pos2::new(origin.x + tip[0] / ppp, origin.y + tip[1] / ppp);
                    let [kr, kg, kb] = input.view.key_colours[2];
                    back.circle(at, (tip - at).length(), Color32::from_rgb(kr, kg, kb), egui::Stroke::new(1.5, p.text));
                }
                OverlayKind::Line | OverlayKind::Dashes => {
                    let Some(tip) = o.tip else { continue };
                    let tip = Pos2::new(origin.x + tip[0] / ppp, origin.y + tip[1] / ppp);
                    let [kr, kg, kb] = input.view.key_colours[3];
                    let stroke = egui::Stroke::new(2.0, Color32::from_rgb(kr, kg, kb));
                    if o.kind == OverlayKind::Dashes {
                        back.extend(egui::Shape::dashed_line(&[at, tip], stroke, 8.0, 6.0));
                    } else {
                        back.line_segment([at, tip], stroke);
                    }
                }
                OverlayKind::Support => {
                    let out = o
                        .tip
                        .map_or(Vec2::new(0.0, -1.0), |t| Vec2::new(t[0], t[1]));
                    let side = Vec2::new(-out.y, out.x);
                    let [kr, kg, kb] = input.view.key_colours[1];
                    let col = Color32::from_rgb(kr, kg, kb);
                    // A triangle standing on the face with hatching under it, and the held directions beside.
                    let base = at + out * 22.0;
                    back.add(egui::Shape::convex_polygon(
                        vec![at, base + side * 12.0, base - side * 12.0],
                        with_alpha(col, 200),
                        egui::Stroke::new(1.5, col),
                    ));
                    for k in [-1.0f32, 0.0, 1.0] {
                        let a = base + side * (12.0 * k);
                        back.line_segment(
                            [a, a + out * 7.0 - side * 4.0],
                            egui::Stroke::new(1.5, col),
                        );
                    }
                    if !o.text.is_empty() {
                        let galley = back.layout_no_wrap(
                            o.text.clone(),
                            egui::FontId::monospace(11.0),
                            p.text,
                        );
                        let rect = clamp_in(Rect::from_center_size(
                            base + out * 24.0,
                            galley.size() + Vec2::new(6.0, 2.0),
                        ));
                        back.rect(
                            rect,
                            3.0,
                            with_alpha(p.panel, 225),
                            egui::Stroke::new(1.0, col),
                            egui::StrokeKind::Inside,
                        );
                        back.galley(rect.center() - galley.size() / 2.0, galley, p.text);
                    }
                }
                OverlayKind::Constraint => {
                    let galley = painter.layout_no_wrap(
                        o.text.clone(),
                        egui::FontId::monospace(10.0),
                        p.dim,
                    );
                    let rect = Rect::from_center_size(at, galley.size() + Vec2::new(6.0, 2.0));
                    painter.rect(
                        rect,
                        3.0,
                        with_alpha(p.panel, 215),
                        egui::Stroke::new(1.0, p.line),
                        egui::StrokeKind::Inside,
                    );
                    painter.galley(rect.center() - galley.size() / 2.0, galley, p.dim);
                }
            }
        }
    }

    fn selection_box(&self, ctx: &egui::Context, input: &GuiInput, p: &Palette) {
        let Some((a, b)) = input.box_drag else { return };
        let ppp = ctx.pixels_per_point();
        let pt = |q: (f64, f64)| Pos2::new(q.0 as f32 / ppp, q.1 as f32 / ppp);
        let r = Rect::from_two_pos(pt(a), pt(b));
        let painter = ctx.layer_painter(egui::LayerId::new(
            Order::Foreground,
            Id::new("selection-box"),
        ));
        painter.rect(
            r,
            2.0,
            p.accent.gamma_multiply(0.16),
            egui::Stroke::new(1.0, p.accent),
            egui::StrokeKind::Inside,
        );
    }

    /// What the colours mean, in the corner of the model the model covers least: the field's name and unit over a colour bar with its values for a
    /// result (click the name for the next field), or the colour key of the model's own state (body, support, load, selected).
    fn contour_legend(
        &mut self,
        ctx: &egui::Context,
        input: &GuiInput,
        p: &Palette,
        out: &mut Vec<Outcome>,
    ) {
        use crate::gpu_viewer::text::colormap;
        // Four significant figures: a tick label is read at a glance.
        let legend_value = |v: f32| -> String {
            let a = v.abs();
            if v == 0.0 {
                "0".into()
            } else if !(1e-2..1e5).contains(&a) {
                format!("{v:.3e}")
            } else if a >= 100.0 {
                format!("{v:.1}")
            } else {
                format!("{v:.3}")
            }
        };
        let Some(vp) = self.viewport else { return };
        let geometry = input.editor.is_some_and(|e| e.geometry_view());
        let scene = input.scene();
        // Only the model's own state or a result has colours worth explaining (a sketch's tubes or a placeholder have none).
        let result = input.editor.is_none_or(|e| e.shows_result());
        if !(geometry || result && input.view.show_contour) {
            return;
        }
        let swatch = |t: f32| {
            let [r, g, b] = colormap(t);
            Color32::from_rgb(r, g, b)
        };
        // Both can be dragged anywhere the docks leave, the inspector's column included (the position is kept while the window
        // runs). Unmoved, each starts in the corner of the model's viewport the model covers least: the key under the tool pill
        // at the right edge, the result legend at the bottom right, unless the model fills that corner.
        let slot = usize::from(!geometry);
        let room = self.room.unwrap_or(vp).union(vp);
        let area = Id::new(if geometry {
            "colour-key"
        } else {
            "contour-legend"
        });
        // egui sizes a new area at this before it is measured, and keeps the pivot it then constrains: never wider than the viewport.
        let compact_thread_key = geometry && input.editor.is_some_and(|e| e.adjustable_shading()) && !self.thread_key_open;
        let size = corner_slot_size(
            if compact_thread_key {
                Vec2::new(170.0, 34.0)
            } else if geometry {
                Vec2::new(150.0, 170.0)
            } else {
                Vec2::new(260.0, 250.0)
            },
            vp,
        );
        // egui keeps an area's position after its first frame: while it does, the pivot only has to stay the same.
        let cached = if ctx.memory(|m| m.area_rect(area).is_some()) {
            self.legend_corner[slot]
        } else {
            None
        };
        let (pivot, start) = match (cached, input.view.panel_pos[slot]) {
            (Some((c, at)), _) => (c.align(), at),
            // A stored position is a fraction of that room, so a resized window cannot strand the panel (`constrain_to`
            // keeps it inside).
            (None, Some(f)) => {
                self.legend_corner[slot] = None;
                (
                    Align2::LEFT_TOP,
                    Pos2::new(
                        room.left() + f[0] * room.width(),
                        room.top() + f[1] * room.height(),
                    ),
                )
            }
            (None, None) if compact_thread_key => (Align2::RIGHT_TOP, Pos2::new(vp.right() - 12.0, vp.top() + 12.0)),
            (None, None) => {
                let preferred = if geometry {
                    Corner::TopRight
                } else {
                    Corner::BottomRight
                };
                let v = input.view;
                let cam = crate::gpu_viewer::editor::camera::Camera {
                    yaw: v.yaw,
                    pitch: v.pitch,
                    zoom: v.zoom,
                    aspect: vp.width().max(1.0) / vp.height().max(1.0),
                    pan: v.pan,
                };
                let screen: Vec<Pos2> = scene
                    .positions
                    .iter()
                    .map(|&q| {
                        let (ndc, _) = cam.project(q);
                        Pos2::new(
                            vp.left() + (ndc[0] + 1.0) * 0.5 * vp.width(),
                            vp.top() + (1.0 - ndc[1]) * 0.5 * vp.height(),
                        )
                    })
                    .collect();
                let at = |i: &u32| screen.get(*i as usize).copied().unwrap_or(Pos2::ZERO);
                let triangles = scene
                    .triangles
                    .chunks_exact(3)
                    .map(|t| [at(&t[0]), at(&t[1]), at(&t[2])]);
                let (c, slot_rect) = emptiest_corner(vp, size, triangles, preferred);
                let at = c.align().pos_in_rect(&slot_rect);
                self.legend_corner[slot] = Some((c, at));
                (c.align(), at)
            }
        };
        let shown = egui::Area::new(area)
            .fade_in(false)
            .movable(true)
            .constrain_to(room)
            .pivot(pivot)
            .default_pos(start)
            .default_size(size)
            .order(Order::Middle)
            .show(ctx, |ui| {
                panels::popup_frame(p)
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        // Text that can be selected would take the drag that moves the panel.
                        ui.style_mut().interaction.selectable_labels = false;
                        if geometry {
                            if input.editor.is_some_and(|e| e.adjustable_shading()) {
                                let r = ui.small_button("Colours / shading");
                                self.targets.push(("Colours / shading".into(), r.rect));
                                if r.clicked() {
                                    self.thread_key_open = !self.thread_key_open;
                                }
                                if !self.thread_key_open { return; }
                            }
                            ui.label(
                                egui::RichText::new("COLOUR KEY  (drag to move)")
                                    .small()
                                    .strong()
                                    .color(p.dim),
                            );
                            let labels = input
                                .editor
                                .map_or(["Body", "Support", "Load", "Selected"], |e| {
                                    e.key_labels()
                                });
                            for (k, name) in labels.into_iter().enumerate() {
                                ui.horizontal(|ui| {
                                    // Clicking the swatch opens a colour picker; every change is applied at once and kept.
                                    let mut rgb = input.view.key_colours[k];
                                    let r =
                                        egui::color_picker::color_edit_button_srgb(ui, &mut rgb);
                                    self.targets.push((format!("{name} colour"), r.rect));
                                    if r.changed() {
                                        out.push(Outcome::Action(UiAction::Command(
                                            Command::SetKeyColour(k, rgb),
                                        )));
                                    }
                                    ui.label(name);
                                });
                            }
                            if input.editor.is_some_and(|e| e.adjustable_shading()) {
                                let r = ui.add(egui::Slider::new(&mut self.shade_intensity, 0.1..=1.8).text("Shading intensity"));
                                self.targets.push(("Shading intensity".into(), r.rect));
                            }
                            if input.view.key_colours
                                != crate::gpu_viewer::display::default_key_colours()
                            {
                                let r = ui.small_button("Reset colours");
                                self.targets.push(("Reset colours".into(), r.rect));
                                if r.clicked() {
                                    out.push(Outcome::Action(UiAction::Command(
                                        Command::ResetKeyColours,
                                    )));
                                }
                            }
                            return;
                        }
                        let view = input.view;
                        let name = view.field_name(scene);
                        let unit = input
                            .editor
                            .map(|e| e.field_unit(&name))
                            .unwrap_or_default();
                        let [lo, hi] = view.range(scene);
                        let title = if unit.is_empty() {
                            name.clone()
                        } else {
                            format!("{name} [{unit}]")
                        };
                        ui.set_max_width(250.0);
                        let cycles = !scene.fields.is_empty();
                        let r = ui.add(
                            egui::Button::new(egui::RichText::new(&title).strong())
                                .frame(false)
                                .wrap(),
                        );
                        self.targets.push((format!("{name} legend"), r.rect));
                        if cycles {
                            let r = r.on_hover_text("Click, or press F, for the next result field");
                            if r.clicked() {
                                out.push(Outcome::Action(UiAction::Command(Command::CycleField {
                                    forward: true,
                                })));
                            }
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let (bar, _) = ui
                                .allocate_exact_size(Vec2::new(16.0, 170.0), egui::Sense::hover());
                            let n = 48;
                            for k in 0..n {
                                let t0 = k as f32 / n as f32;
                                let y0 = bar.bottom() - bar.height() * (t0 + 1.0 / n as f32);
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        Pos2::new(bar.left(), y0),
                                        Vec2::new(bar.width(), bar.height() / n as f32 + 0.5),
                                    ),
                                    0.0,
                                    swatch(t0 + 0.5 / n as f32),
                                );
                            }
                            ui.painter().rect_stroke(
                                bar,
                                0.0,
                                egui::Stroke::new(1.0, p.line),
                                egui::StrokeKind::Inside,
                            );
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                // Five ticks from the largest value at the top to the smallest at the bottom.
                                for (k, frac) in
                                    [1.0f32, 0.75, 0.5, 0.25, 0.0].into_iter().enumerate()
                                {
                                    ui.label(
                                        egui::RichText::new(legend_value(lo + (hi - lo) * frac))
                                            .monospace()
                                            .size(11.0)
                                            .color(p.text),
                                    );
                                    if k < 4 {
                                        ui.add_space(170.0 / 4.0 - 14.0);
                                    }
                                }
                            });
                        });
                        if cycles {
                            ui.label(
                                egui::RichText::new(format!(
                                    "field {} of {}",
                                    view.field.min(scene.fields.len()) + 1,
                                    scene.fields.len() + 1
                                ))
                                .small()
                                .color(p.dim),
                            );
                        }
                    });
            });
        // Where the panel was left is kept, relative to the room it moves in.
        if shown.response.drag_stopped() {
            let min = shown.response.rect.min;
            let frac = [
                (min.x - room.left()) / room.width().max(1.0),
                (min.y - room.top()) / room.height().max(1.0),
            ];
            out.push(Outcome::Action(UiAction::Command(Command::SetPanelPos(
                slot, frac,
            ))));
        }
    }

    /// The value card an editor has open (a constraint's directions, a load's numbers, a load case), beside the face's menu.
    fn value_card(
        &mut self,
        ctx: &egui::Context,
        input: &GuiInput,
        p: &Palette,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
    ) {
        use crate::gpu_viewer::ui::CardRow;
        let Some(card) = input.editor.and_then(|e| e.value_card()) else {
            if self.card_key.take().is_some() {
                self.menu_at = None;
            }
            return;
        };
        let fresh = self.card_key.as_deref() != Some(card.title.as_str());
        self.card_key = Some(card.title.clone());
        let vp = self.viewport.unwrap_or(Rect::from_min_size(
            Pos2::new(240.0, 60.0),
            Vec2::new(600.0, 500.0),
        ));
        let at = self
            .menu_at
            .map_or(vp.left_top() + Vec2::new(24.0, 90.0), |m| {
                m + Vec2::new(10.0, 0.0)
            });
        let mut first = true;
        let mut applied = false;
        egui::Area::new(Id::new("value-card"))
            .fade_in(false)
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ctx, |ui| {
                panels::popup_frame(p).show(ui, |ui| {
                    ui.set_width(card.width);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&card.title).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(&card.tag)
                                    .small()
                                    .monospace()
                                    .color(p.dim),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    for row in &card.rows {
                        match row {
                            CardRow::Toggle { label, on, action } => {
                                let r = ui.add(
                                    egui::Button::new(label)
                                        .selected(*on)
                                        .min_size(Vec2::new(ui.available_width(), 0.0)),
                                );
                                self.targets.push((label.clone(), r.rect));
                                if r.clicked() {
                                    out.push(Outcome::Action(*action));
                                }
                            }
                            CardRow::Field {
                                label,
                                text,
                                index,
                                unit,
                            } => {
                                ui.horizontal(|ui| {
                                    ui.label(label);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !unit.is_empty() {
                                            ui.label(
                                                egui::RichText::new(unit).small().color(p.dim),
                                            );
                                        }
                                        let mut edited = text.clone();
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut edited)
                                                .id(Id::new(("card-field", *index)))
                                                .desired_width(110.0)
                                                .horizontal_align(Align::RIGHT),
                                        );
                                        self.targets.push((format!("{label} field"), r.rect));
                                        if fresh && first {
                                            // The first field takes the keyboard with its text selected: typing replaces the suggestion.
                                            r.request_focus();
                                            let id = Id::new(("card-field", *index));
                                            if let Some(mut st) =
                                                egui::TextEdit::load_state(ctx, id)
                                            {
                                                st.cursor.set_char_range(Some(
                                                    egui::text::CCursorRange::two(
                                                        egui::text::CCursor::new(0),
                                                        egui::text::CCursor::new(
                                                            text.chars().count(),
                                                        ),
                                                    ),
                                                ));
                                                st.store(ctx, id);
                                            }
                                        }
                                        first = false;
                                        if edited != *text {
                                            out.push(Outcome::CardField {
                                                index: *index,
                                                text: edited,
                                            });
                                        }
                                        if r.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                        {
                                            applied = true;
                                        }
                                    });
                                });
                            }
                            CardRow::Text(t) => {
                                ui.label(egui::RichText::new(t).small().color(p.dim));
                            }
                            CardRow::Select {
                                label,
                                selected,
                                options,
                            } => {
                                let parent_layer = ui.layer_id();
                                let response = egui::ComboBox::from_id_salt(label)
                                    .selected_text(selected)
                                    .show_ui(ui, |ui| {
                                        // Value cards also use Foreground; keep their dropdown
                                        // above the card so rows below cannot paint over it.
                                        ui.ctx().set_sublayer(parent_layer, ui.layer_id());
                                        for (name, action) in options {
                                            let r = ui.selectable_label(name == selected, name);
                                            self.targets.push((name.clone(), r.rect));
                                            if r.clicked() {
                                                out.push(Outcome::Action(*action));
                                            }
                                        }
                                    });
                                self.targets
                                    .push((format!("{label} dropdown"), response.response.rect));
                            }
                            CardRow::Choice {
                                label,
                                detail,
                                action,
                                current,
                            } => {
                                let text = egui::RichText::new(label);
                                let r = ui.add(
                                    egui::Button::new(text)
                                        .selected(*current)
                                        .min_size(Vec2::new(ui.available_width(), 0.0))
                                        .shortcut_text(
                                            egui::RichText::new(detail).small().color(p.dim),
                                        ),
                                );
                                self.targets.push((label.clone(), r.rect));
                                if r.clicked() {
                                    out.push(Outcome::Action(*action));
                                }
                            }
                        }
                    }
                    ui.add_space(6.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let go = ui.add(
                            egui::Button::new(
                                egui::RichText::new(&card.apply_label).color(p.on_accent),
                            )
                            .fill(p.accent),
                        );
                        self.targets.push((card.apply_label.clone(), go.rect));
                        if go.clicked() {
                            applied = true;
                        }
                        let no = ui.button("Cancel");
                        self.targets.push(("Cancel".into(), no.rect));
                        if no.clicked() {
                            out.push(Outcome::Action(card.cancel));
                        }
                    });
                });
            });
        if applied {
            out.push(Outcome::Action(card.apply));
        }
        let _ = hint;
    }

    /// The panel for custom viewport colours: one colour or a top-to-bottom gradient. Every change is applied at once.
    fn background_picker(
        &mut self,
        ctx: &egui::Context,
        current: Background,
        p: &Palette,
        out: &mut Vec<Outcome>,
    ) {
        if !self.bg_picker {
            return;
        }
        let theme = self.background_rgb();
        let (top, bottom) = current.colors(theme);
        let (mut top, mut bottom, mut gradient) = (
            top,
            bottom,
            matches!(
                current,
                Background::Gradient { .. } | Background::GreyToWhite | Background::BlackToGrey
            ),
        );
        let mut open = true;
        let mut changed = false;
        // Bottom left of the model: the tool pill owns the top, the inspector the right.
        let at = self.viewport.map_or(Pos2::new(240.0, 400.0), |r| {
            r.left_bottom() + Vec2::new(16.0, -16.0)
        });
        egui::Window::new("Background")
            .id(Id::new("background-picker"))
            .order(Order::Foreground)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(at)
            .frame(panels::popup_frame(p).inner_margin(egui::Margin::same(12)))
            .show(ctx, |ui| {
                changed |= ui
                    .checkbox(&mut gradient, "Gradient (top to bottom)")
                    .changed();
                ui.horizontal(|ui| {
                    changed |= egui::color_picker::color_edit_button_srgb(ui, &mut top).changed();
                    ui.label(if gradient { "Top" } else { "Colour" });
                });
                if gradient {
                    ui.horizontal(|ui| {
                        changed |=
                            egui::color_picker::color_edit_button_srgb(ui, &mut bottom).changed();
                        ui.label("Bottom");
                    });
                }
            });
        // A preset stays itself until a colour or the gradient switch is touched.
        if changed {
            let next = if gradient {
                Background::Gradient { top, bottom }
            } else {
                Background::Solid(top)
            };
            out.push(Outcome::Action(UiAction::Command(Command::SetBackground(
                next,
            ))));
        }
        self.bg_picker = open;
    }

    /// Right-click menu and the lists a click on the model asks for.
    fn floating_list(
        &mut self,
        ctx: &egui::Context,
        p: &Palette,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
    ) {
        let Some(f) = self.floating.take() else {
            return;
        };
        let mut chosen = false;
        let resp = egui::Area::new(Id::new("floating-list"))
            .fade_in(false)
            .order(Order::Foreground)
            .fixed_pos(f.at)
            .constrain(true)
            .show(ctx, |ui| {
                panels::popup_frame(p).show(ui, |ui| {
                    ui.set_width(Self::list_width(ui, &f.items));
                    chosen = ui
                        .with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                            self.items_ui(ui, &f.items, p, out, hint)
                        })
                        .inner;
                });
            });
        self.floating_rect = Some(resp.response.rect);
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|q| !resp.response.rect.contains(q));
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !(chosen || pressed_outside || escape) {
            self.floating = Some(f);
        }
    }

    /// Width a list of entries needs: the widest label plus its shortcut and the button padding.
    fn list_width(ui: &egui::Ui, items: &[Item]) -> f32 {
        let text = |t: egui::RichText| {
            egui::WidgetText::from(t)
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Button,
                )
                .size()
                .x
        };
        let pad = 2.0 * ui.spacing().button_padding.x + ui.spacing().icon_spacing;
        let widest = items
            .iter()
            .map(|i| match i {
                Item::Entry(e) if e.shortcut.is_empty() => {
                    text(egui::RichText::new(&e.label)) + pad
                }
                Item::Entry(e) => {
                    text(egui::RichText::new(&e.label))
                        + text(egui::RichText::new(&e.shortcut).small())
                        + pad
                        + 24.0
                }
                Item::Heading(h) => text(egui::RichText::new(h).small()),
                Item::Separator => 0.0,
            })
            .fold(0.0, f32::max);
        widest.ceil().clamp(120.0, 420.0)
    }

    /// One list of entries: entries, separators and headings. True when an entry was chosen.
    fn items_ui(
        &mut self,
        ui: &mut egui::Ui,
        items: &[Item],
        p: &Palette,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
    ) -> bool {
        let mut chosen = false;
        for item in items {
            match item {
                Item::Entry(e) => chosen |= self.entry_button(ui, e, p, out, hint, true),
                Item::Separator => {
                    ui.separator();
                }
                Item::Heading(h) => {
                    ui.label(egui::RichText::new(h).small().color(p.dim));
                }
            }
        }
        chosen
    }

    /// A button for `e`: checked entries are highlighted, unavailable ones dim but still explain themselves when
    /// clicked. True when clicked.
    fn entry_button(
        &mut self,
        ui: &mut egui::Ui,
        e: &Entry,
        p: &Palette,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
        wide: bool,
    ) -> bool {
        let mut label = egui::RichText::new(&e.label);
        if !e.enabled {
            label = label.color(p.dim.gamma_multiply(0.75));
        }
        let mut b = egui::Button::new(label).selected(e.checked == Some(true));
        if !e.shortcut.is_empty() && wide {
            b = b.shortcut_text(egui::RichText::new(&e.shortcut).small().color(p.dim));
        }
        let r = ui.add(b);
        self.targets.push((e.label.clone(), r.rect));
        if r.hovered() {
            *hint = Some(e.hover_text());
        }
        let r = r.on_hover_text(e.hover_text());
        if r.clicked() {
            out.push(match (&e.reason, e.enabled) {
                (Some(reason), false) => Outcome::Blocked(reason.clone()),
                _ => Outcome::Action(e.action),
            });
            ui.close();
            return true;
        }
        false
    }

    fn palette_window(
        &mut self,
        ctx: &egui::Context,
        menus: &[crate::gpu_viewer::menu::Menu],
        p: &Palette,
        out: &mut Vec<Outcome>,
    ) {
        let Some(mut st) = self.palette.take() else {
            return;
        };
        let rows = palette_entries(menus, &st.query);
        st.item = st.item.min(rows.len().saturating_sub(1));
        let mut keep = true;
        let mut run: Option<usize> = None;
        let (down, up, enter, escape) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if down && !rows.is_empty() {
            st.item = (st.item + 1) % rows.len();
        }
        if up && !rows.is_empty() {
            st.item = (st.item + rows.len() - 1) % rows.len();
        }
        if escape {
            keep = false;
        }
        if enter && !rows.is_empty() {
            run = Some(st.item);
        }
        let resp = egui::Area::new(Id::new("palette"))
            .fade_in(false)
            .order(Order::Foreground)
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 64.0))
            .show(ctx, |ui| {
                panels::popup_frame(p).show(ui, |ui| {
                    ui.set_width(520.0);
                    let edit = egui::TextEdit::singleline(&mut st.query)
                        .hint_text("Search commands")
                        .desired_width(f32::INFINITY)
                        .margin(Vec2::new(8.0, 6.0));
                    let r = ui.add(edit);
                    if st.fresh {
                        r.request_focus();
                        st.fresh = false;
                    }
                    ui.add_space(2.0);
                    if rows.is_empty() {
                        ui.label(egui::RichText::new("No command matches").color(p.dim));
                    }
                    for (k, e) in rows.iter().enumerate() {
                        let mut label = egui::RichText::new(&e.label);
                        if !e.enabled {
                            label = label.color(p.dim);
                        }
                        let mut b = egui::Button::new(label)
                            .selected(k == st.item)
                            .min_size(Vec2::new(ui.available_width(), 0.0));
                        if !e.shortcut.is_empty() {
                            b = b.shortcut_text(
                                egui::RichText::new(&e.shortcut).small().color(p.dim),
                            );
                        }
                        let r = ui.add(b);
                        self.targets.push((format!("palette {}", e.label), r.rect));
                        if r.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                            st.item = k;
                        }
                        if r.clicked() {
                            run = Some(k);
                        }
                        if let Some(reason) =
                            e.reason.as_ref().filter(|_| k == st.item && !e.enabled)
                        {
                            ui.label(egui::RichText::new(reason).small().color(p.warn));
                        }
                    }
                });
            });
        let pressed_outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|q| !resp.response.rect.contains(q));
        if pressed_outside {
            keep = false;
        }
        if let Some(k) = run {
            let e = &rows[k];
            match (&e.reason, e.enabled) {
                (Some(reason), false) => out.push(Outcome::Blocked(reason.clone())),
                _ => {
                    out.push(Outcome::Action(e.action));
                    keep = false;
                }
            }
        }
        if keep {
            self.palette = Some(st);
        }
    }

    fn selected_tab<'a>(&self, tabs: &'a [RibbonTab]) -> Option<&'a RibbonTab> {
        tabs.get(self.tab)
    }
}

/// A corner of the model's viewport a movable panel can start in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    fn align(self) -> Align2 {
        match self {
            Corner::TopLeft => Align2::LEFT_TOP,
            Corner::TopRight => Align2::RIGHT_TOP,
            Corner::BottomLeft => Align2::LEFT_BOTTOM,
            Corner::BottomRight => Align2::RIGHT_BOTTOM,
        }
    }
}

/// A panel slot of about `size` that fits `vp` with its margins (a narrow viewport keeps the panel's pivot corner inside).
fn corner_slot_size(size: Vec2, vp: Rect) -> Vec2 {
    size.min(vp.size() - Vec2::splat(2.0 * CORNER_SIDE))
        .max(Vec2::ZERO)
}

/// Gap between a corner panel and the viewport's sides.
const CORNER_SIDE: f32 = 12.0;

/// Where a panel of about `size` starts when nobody has moved it: the corner slot of `vp` the projected model `triangles`
/// cover least, measured on a grid of samples in each slot (ties keep `preferred`, then the order below). The top slots sit
/// under the tool pill.
fn emptiest_corner(
    vp: Rect,
    size: Vec2,
    triangles: impl Iterator<Item = [Pos2; 3]>,
    preferred: Corner,
) -> (Corner, Rect) {
    const GRID: usize = 12;
    const SIDE: f32 = CORNER_SIDE;
    const UNDER_PILL: f32 = 150.0;
    let size = corner_slot_size(size, vp);
    let (left, right) = (
        vp.left() + SIDE,
        (vp.right() - size.x - SIDE).max(vp.left() + SIDE),
    );
    let (top, bottom) = (
        (vp.top() + UNDER_PILL)
            .min(vp.bottom() - size.y)
            .max(vp.top()),
        (vp.bottom() - size.y - SIDE).max(vp.top()),
    );
    let at = |c: Corner| match c {
        Corner::TopLeft => Pos2::new(left, top),
        Corner::TopRight => Pos2::new(right, top),
        Corner::BottomLeft => Pos2::new(left, bottom),
        Corner::BottomRight => Pos2::new(right, bottom),
    };
    let mut order = vec![preferred];
    order.extend(
        [
            Corner::BottomRight,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::TopLeft,
        ]
        .into_iter()
        .filter(|&c| c != preferred),
    );
    let slots: Vec<Rect> = order
        .iter()
        .map(|&c| Rect::from_min_size(at(c), size))
        .collect();
    let samples: Vec<Vec<Pos2>> = slots
        .iter()
        .map(|r| {
            (0..GRID * GRID)
                .map(|k| {
                    r.min
                        + Vec2::new((k % GRID) as f32 + 0.5, (k / GRID) as f32 + 0.5)
                            * (r.size() / GRID as f32)
                })
                .collect()
        })
        .collect();
    let mut hit = vec![vec![false; GRID * GRID]; slots.len()];
    let inside = |q: Pos2, [a, b, c]: [Pos2; 3]| {
        let side = |p: Pos2, u: Pos2, v: Pos2| (v - u).x * (p - u).y - (v - u).y * (p - u).x;
        let (d1, d2, d3) = (side(q, a, b), side(q, b, c), side(q, c, a));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    for t in triangles {
        let bounds = Rect::from_points(&t);
        for (k, r) in slots.iter().enumerate() {
            if !r.intersects(bounds) {
                continue;
            }
            for (j, &q) in samples[k].iter().enumerate() {
                if !hit[k][j] && bounds.contains(q) && inside(q, t) {
                    hit[k][j] = true;
                }
            }
        }
    }
    let covered: Vec<usize> = hit
        .iter()
        .map(|h| h.iter().filter(|&&x| x).count())
        .collect();
    // The first slot with the fewest points (`min_by_key` keeps the first of equals).
    let best = (0..slots.len()).min_by_key(|&k| covered[k]).unwrap_or(0);
    (order[best], slots[best])
}

/// `Color32` with its alpha replaced.
pub(crate) fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

#[cfg(test)]
impl Gui {
    /// What the docks left last frame (points): the viewport plus the inspector's column.
    pub(crate) fn room(&self) -> Option<Rect> {
        self.room
    }

    /// Select the ribbon tab called `title` (tests and snapshots).
    pub(crate) fn select_tab_named(&mut self, input: &GuiInput, title: &str) {
        let mctx = MenuContext {
            view: input.view,
            scene: input.scene(),
            results: if input.editor.is_some() {
                1
            } else {
                input.scenes.len()
            },
            editor: input.editor,
            visible: self.visible,
            adaptive: self.adapt.enabled,
        };
        if let Some(i) = menus::ribbon(&mctx).iter().position(|t| t.title == title) {
            self.tab = i;
        }
    }
}

#[cfg(test)]
mod corner_tests {
    use super::*;

    fn vp() -> Rect {
        Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(1000.0, 700.0))
    }

    /// An axis-aligned rectangle as two triangles.
    fn quad(a: Pos2, b: Pos2) -> Vec<[Pos2; 3]> {
        let (c, d) = (Pos2::new(b.x, a.y), Pos2::new(a.x, b.y));
        vec![[a, c, b], [a, b, d]]
    }

    #[test]
    fn a_partly_covered_corner_loses_to_a_less_covered_one() {
        let size = Vec2::new(260.0, 250.0);
        // The bottom right slot is half covered, the top right a sliver: the top right wins although it is not preferred.
        let mut model = quad(Pos2::new(700.0, 610.0), Pos2::new(1095.0, 745.0));
        model.extend(quad(Pos2::new(1050.0, 150.0), Pos2::new(1095.0, 745.0)));
        model.extend(quad(Pos2::new(105.0, 200.0), Pos2::new(600.0, 745.0)));
        let (c, _) = emptiest_corner(vp(), size, model.into_iter(), Corner::BottomRight);
        assert_eq!(c, Corner::TopRight);
    }

    #[test]
    fn an_empty_model_or_a_clear_preferred_corner_keeps_the_preferred_corner() {
        let size = Vec2::new(260.0, 250.0);
        let (c, at) = emptiest_corner(vp(), size, std::iter::empty(), Corner::BottomRight);
        assert_eq!(
            (c, at.max),
            (Corner::BottomRight, Pos2::new(1100.0 - 12.0, 750.0 - 12.0))
        );
        assert_eq!(
            c.align().pos_in_rect(&at),
            at.max,
            "the panel hugs the corner by its pivot"
        );
        // A model in the middle leaves every corner clear: still the preferred one.
        let middle = quad(Pos2::new(550.0, 350.0), Pos2::new(650.0, 450.0)).into_iter();
        assert_eq!(
            emptiest_corner(vp(), size, middle, Corner::TopRight),
            (
                Corner::TopRight,
                Rect::from_min_size(Pos2::new(828.0, 200.0), size)
            )
        );
    }

    #[test]
    fn a_model_filling_the_preferred_corner_moves_the_panel_to_the_emptiest_one() {
        let size = Vec2::new(260.0, 250.0);
        // A lug drawn along the bottom edge, its head at the right: both bottom corners and the top right are covered,
        // the top left not at all. Two big triangles each, no vertex inside any slot: coverage is by area, not by nodes.
        let mut model = quad(Pos2::new(105.0, 600.0), Pos2::new(1095.0, 700.0));
        model.extend(quad(Pos2::new(950.0, 250.0), Pos2::new(1050.0, 700.0)));
        let (c, at) = emptiest_corner(vp(), size, model.into_iter(), Corner::BottomRight);
        assert_eq!(
            (c, at.min),
            (Corner::TopLeft, Pos2::new(112.0, 200.0)),
            "the top-left slot under the tool pill"
        );
    }

    #[test]
    fn a_viewport_smaller_than_the_panel_keeps_the_slot_inside_its_top_left() {
        let small = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 180.0));
        let (_, at) = emptiest_corner(
            small,
            Vec2::new(260.0, 250.0),
            std::iter::empty(),
            Corner::BottomRight,
        );
        assert!(small.contains_rect(at), "{at:?}");
        assert_eq!(at.max, Pos2::new(188.0, 168.0));
    }
}
