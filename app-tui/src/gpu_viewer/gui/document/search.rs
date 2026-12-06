//! The Search page (`Document::sidebar` is set): an opening screen with one big Find card (headline, how the text is
//! read, the folder, the match mode and the switches, recent searches, presets and the fast index below it), and
//! after a search a compact version of the same card, a notice, a stats strip, one menu per narrowing facet and the two
//! cards (result feed and preview) that `page_layout` places. Progress is a floating capsule, so the per-file status
//! and the ticker stay visible whatever the page is scrolled to.
//!
//! Only data from the `Document` is drawn and only `Outcome`s leave, as everywhere in `gui`. Menus are dropdown
//! popovers (`drop:` keys of `Gui::popover`: anchored, no scrim, closed by a press outside).
mod feed;

use super::super::{page_layout, panels, theme::Palette, with_alpha, Gui};
use super::{ribbon, segment_width, segmented_width, RIBBON_H};
use crate::gpu_viewer::{
    menu::{Entry, Outcome},
    ui::{DocInput, DocNarrow, DocNarrowSection, DocPanel, DocSidebar, Document},
};
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Id, Layout, Margin, Pos2, Rect, RichText, Sense,
    Stroke, UiBuilder, Vec2,
};

/// Widest the opening screen's column gets.
const IDLE_COLUMN: f32 = 940.0;
/// Below this width the three opening cards stack.
const STACK_CARDS: f32 = 760.0;
/// Rows a card on the opening screen shows (the header menus hold the whole list).
const CARD_ROWS: usize = 5;
/// Taller than this, the page keeps its status strip at the bottom; shorter, the strip is left out.
const STRIP_MIN_PAGE_H: f32 = 260.0;

/// The frame of a card on the Search page: rounded, softly shadowed, a hair of border.
pub(super) fn card(p: &Palette, radius: u8, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, with_alpha(p.line, 220)))
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(Margin::same(margin))
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(if p.dark { 70 } else { 26 }),
        })
}

/// A small-caps caption.
fn caption(ui: &mut egui::Ui, text: &str, p: &Palette) {
    ui.label(RichText::new(text.to_uppercase()).size(10.5).strong().color(p.dim));
}

/// "FILE TYPE" as "File type".
fn sentence_case(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut chars = lower.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The header's controls, in the order they are drawn left to right.
enum Pill<'a> {
    Recent,
    Presets,
    Index,
    Panel(&'a DocPanel),
}

impl Gui {
    /// Draw the Search page in `inner` (`area` is the page with its margin, for what floats over it).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_page(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        inner: Rect,
        doc: &Document,
        p: &Palette,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
    ) {
        let Some(sb) = &doc.sidebar else { return };
        self.doc.shown = self.doc.live.unwrap_or(self.doc.layout);
        let strip_room = if doc.ribbon.is_some() && inner.height() > STRIP_MIN_PAGE_H { RIBBON_H } else { 0.0 };
        let body = Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.bottom() - strip_room));
        ui.scope_builder(UiBuilder::new().max_rect(body).id_salt("document"), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("document-page")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 12.0);
                    ui.add_space(4.0);
                    self.header_row(ui, doc, sb, p, out, hint);
                    if sb.idle {
                        let full = ui.available_width();
                        let column = full.min(IDLE_COLUMN);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(((full - column) / 2.0).max(0.0));
                            ui.vertical(|ui| {
                                ui.set_width(column);
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 12.0);
                                self.idle_body(ui, doc, sb, p, out, hint);
                            });
                        });
                    } else {
                        self.finished_body(ui, doc, sb, p, out, hint);
                    }
                });
        });
        if let (Some(r), true) = (&doc.ribbon, strip_room > 0.0) {
            let strip = Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - strip_room + 4.0), inner.max);
            ribbon(ui, strip, r, p);
        }
        // Search or index build in progress: the capsule floats over the page; a finished run shows its summary in the
        // stats strip instead.
        if let Some(pr) = doc.progress.as_ref().filter(|pr| pr.cancel.is_some()) {
            self.run_capsule(ui.ctx(), area, pr, p, out, hint);
        }
    }

    /// The eyebrow at the left; Recent, Presets, the index pill and the panel buttons at the right (under the eyebrow
    /// when the page is narrow).
    fn header_row(&mut self, ui: &mut egui::Ui, doc: &Document, sb: &DocSidebar, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let mut pills = vec![Pill::Recent, Pill::Presets, Pill::Index];
        pills.extend(doc.panels.iter().map(Pill::Panel));
        let eyebrow = doc.header.as_ref().map_or("", |h| h.eyebrow.as_str());
        let wide = ui.available_width() >= 760.0;
        if wide {
            ui.horizontal(|ui| {
                ui.label(RichText::new(eyebrow).size(11.0).strong().color(p.accent));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for pill in pills.iter().rev() {
                        self.header_pill(ui, pill, sb, p, out, hint);
                    }
                });
            });
        } else {
            ui.label(RichText::new(eyebrow).size(11.0).strong().color(p.accent));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for pill in &pills {
                    self.header_pill(ui, pill, sb, p, out, hint);
                }
            });
        }
    }

    fn header_pill(&mut self, ui: &mut egui::Ui, pill: &Pill, sb: &DocSidebar, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        match pill {
            Pill::Panel(panel) => self.panel_buttons(ui, std::slice::from_ref(*panel), p, out, hint),
            Pill::Recent => {
                self.drop_pill(ui, "recent", "Recent", None, 360.0, p, |gui, ui| {
                    gui.recent_rows(ui, sb, usize::MAX, p, out);
                });
            }
            Pill::Presets => {
                self.drop_pill(ui, "presets", "Presets", None, 340.0, p, |gui, ui| {
                    gui.preset_rows(ui, sb, usize::MAX, p, out, hint);
                });
            }
            Pill::Index => {
                let (label, dot) = if sb.index_building {
                    let pulse = (ui.input(|i| i.time) * 3.0).sin() as f32 * 0.5 + 0.5;
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                    ("Index building".to_string(), with_alpha(p.warn, (120.0 + 135.0 * pulse) as u8))
                } else if let Some(n) = sb.index_files {
                    (format!("Index ready · {n} files"), p.good)
                } else {
                    ("No index".to_string(), p.muted)
                };
                self.drop_pill(ui, "index", &label, Some(dot), 340.0, p, |gui, ui| {
                    gui.index_body(ui, sb, p, out, hint);
                });
            }
        }
    }

    /// A pill that opens a dropdown (`drop:{key}`) holding `body`.
    #[allow(clippy::too_many_arguments)]
    fn drop_pill(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        label: &str,
        dot: Option<Color32>,
        width: f32,
        p: &Palette,
        body: impl FnOnce(&mut Gui, &mut egui::Ui),
    ) {
        let full = format!("drop:{key}");
        let open = self.doc.open.as_deref() == Some(full.as_str());
        let r = self.pill(ui, label, dot, true, open, p);
        self.targets.push((label.to_string(), r.rect));
        if r.clicked() {
            self.doc.open = if open { None } else { Some(full.clone()) };
        }
        if self.doc.open.as_deref() == Some(full.as_str()) {
            self.popover(ui.ctx(), &full, r.rect, width, None, p, body);
        }
    }

    /// A 34-point rounded button with an optional state dot and a dropdown arrow.
    pub(super) fn pill(&mut self, ui: &mut egui::Ui, label: &str, dot: Option<Color32>, arrow: bool, open: bool, p: &Palette) -> egui::Response {
        let ink = if open { p.accent } else { p.text };
        let g = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(13.5), ink);
        let width = g.size().x + 26.0 + if dot.is_some() { 14.0 } else { 0.0 } + if arrow { 16.0 } else { 0.0 };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(17),
            if open { with_alpha(p.accent, 34) } else if resp.hovered() { p.raised } else { p.panel },
            Stroke::new(1.0, if open { with_alpha(p.accent, 150) } else { p.line }),
            egui::StrokeKind::Inside,
        );
        let mut x = rect.left() + 13.0;
        if let Some(color) = dot {
            painter.circle_filled(Pos2::new(x + 3.0, rect.center().y), 3.5, color);
            x += 14.0;
        }
        let w = g.size().x;
        painter.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, ink);
        if arrow {
            let c = Pos2::new(x + w + 10.0, rect.center().y);
            let dy = if open { 2.0 } else { -2.0 };
            painter.add(egui::Shape::line(
                vec![c + Vec2::new(-3.5, dy), c + Vec2::new(0.0, -dy), c + Vec2::new(3.5, dy)],
                Stroke::new(1.4, if open { p.accent } else { p.dim }),
            ));
        }
        resp
    }

    /// Recent searches: apply on a click, a cross to drop one. Shows at most `limit` rows.
    fn recent_rows(&mut self, ui: &mut egui::Ui, sb: &DocSidebar, limit: usize, p: &Palette, out: &mut Vec<Outcome>) {
        if sb.recent_searches.is_empty() {
            ui.label(RichText::new("Searches you run appear here.").small().color(p.dim));
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, recent) in sb.recent_searches.iter().enumerate().take(limit) {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
            let cross = Rect::from_min_size(Pos2::new(rect.right() - 28.0, rect.top() + 3.0), Vec2::splat(24.0));
            let on_cross = resp.hovered() && ui.input(|x| x.pointer.latest_pos()).is_some_and(|at| cross.contains(at));
            let painter = ui.painter();
            if resp.hovered() {
                painter.rect_filled(rect, CornerRadius::same(9), p.raised);
            }
            painter.circle_filled(Pos2::new(rect.left() + 12.0, rect.center().y), 3.0, if i == 0 { p.accent } else { p.link });
            let clip = painter.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(cross.left() - 2.0, rect.bottom())).intersect(ui.clip_rect()));
            clip.text(
                Pos2::new(rect.left() + 26.0, rect.center().y),
                Align2::LEFT_CENTER,
                &recent.label,
                FontId::proportional(13.0),
                if resp.hovered() { p.text } else { p.dim },
            );
            if resp.hovered() {
                painter.text(cross.center(), Align2::CENTER_CENTER, "×", FontId::proportional(16.0), if on_cross { p.bad } else { p.muted });
            }
            self.targets.push((recent.label.clone(), rect));
            self.targets.push((format!("Remove recent search {}", i + 1), cross));
            let resp = resp.on_hover_text(if on_cross { "Remove this search" } else { &recent.label });
            if resp.clicked() {
                out.push(Outcome::Action(if on_cross { recent.remove } else { recent.action }));
            }
        }
        if sb.recent_searches.len() > limit {
            ui.label(RichText::new(format!("{} more in the Recent menu", sb.recent_searches.len() - limit)).small().color(p.dim));
        }
    }

    /// Saved presets: apply on a click, a cross to delete one, and a button that saves the current settings.
    fn preset_rows(&mut self, ui: &mut egui::Ui, sb: &DocSidebar, limit: usize, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        ui.spacing_mut().item_spacing.y = 2.0;
        if sb.presets.is_empty() {
            ui.label(RichText::new("Save the current settings to reuse them.").small().color(p.dim));
        }
        for preset in sb.presets.iter().take(limit) {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
            let cross = Rect::from_min_size(Pos2::new(rect.right() - 28.0, rect.top() + 3.0), Vec2::splat(24.0));
            let on_cross = resp.hovered() && ui.input(|x| x.pointer.latest_pos()).is_some_and(|at| cross.contains(at));
            let painter = ui.painter();
            if resp.hovered() {
                painter.rect_filled(rect, CornerRadius::same(9), p.raised);
            }
            painter.circle_stroke(Pos2::new(rect.left() + 12.0, rect.center().y), 3.5, Stroke::new(1.3, p.accent));
            let clip = painter.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(cross.left() - 2.0, rect.bottom())).intersect(ui.clip_rect()));
            clip.text(
                Pos2::new(rect.left() + 26.0, rect.center().y),
                Align2::LEFT_CENTER,
                &preset.label,
                FontId::proportional(13.0),
                if resp.hovered() { p.text } else { p.dim },
            );
            if resp.hovered() {
                painter.text(cross.center(), Align2::CENTER_CENTER, "×", FontId::proportional(16.0), if on_cross { p.bad } else { p.muted });
            }
            self.targets.push((format!("Preset {}", preset.label), rect));
            self.targets.push((format!("Delete preset {}", preset.label), cross));
            let resp = resp.on_hover_text(if on_cross { "Delete this preset" } else { "Apply this preset" });
            if resp.clicked() {
                out.push(Outcome::Action(if on_cross { preset.delete } else { preset.apply }));
            }
        }
        if sb.presets.len() > limit {
            ui.label(RichText::new(format!("{} more in the Presets menu", sb.presets.len() - limit)).small().color(p.dim));
        }
        ui.add_space(4.0);
        let save = Entry::new("Save current settings", "", sb.save_preset);
        self.doc_button(ui, &save, p, out, hint, false);
    }

    /// The fast index: its state and folder, then its actions (build / update, stop, verify content).
    fn index_body(&mut self, ui: &mut egui::Ui, sb: &DocSidebar, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            let color = match sb.index_state.as_str() {
                "Ready" => p.good,
                "Building" => p.warn,
                _ => p.muted,
            };
            ui.painter().circle_filled(dot.center(), 4.0, color);
            ui.label(RichText::new(&sb.index_state).strong().color(p.text));
        });
        if !sb.index_name.is_empty() {
            ui.label(RichText::new(&sb.index_name).size(13.0).color(p.text));
        }
        ui.add(egui::Label::new(RichText::new(&sb.index_detail).small().color(p.dim)).wrap());
        if !sb.index_actions.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for (k, action) in sb.index_actions.iter().enumerate() {
                    self.doc_button(ui, action, p, out, hint, k == 0 && !sb.index_building);
                }
            });
        }
    }

    /// The opening screen: headline, the Find card, the notice and insight, then the three cards.
    fn idle_body(&mut self, ui: &mut egui::Ui, doc: &Document, sb: &DocSidebar, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        if let Some(h) = &doc.header {
            ui.add_space(if ui.available_height() > 560.0 { 22.0 } else { 4.0 });
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(RichText::new(&h.title).size(34.0).strong().color(p.accent)).wrap());
                ui.add(egui::Label::new(RichText::new(&h.subtitle).size(14.0).color(p.dim)).wrap());
            });
            ui.add_space(6.0);
        }
        self.spotlight(ui, doc, sb, true, p, out, hint);
        if let Some(n) = &doc.notice {
            self.notice_banner(ui, n, p, 14, out, hint);
        }
        if let Some(insight) = &doc.insight {
            self.insight_card(ui, insight, p, out, hint);
        }
        self.idle_cards(ui, sb, p, out, hint);
    }

    /// After a search (or while it runs): the compact Find card, notice, insight, stats, facets and the two cards.
    fn finished_body(&mut self, ui: &mut egui::Ui, doc: &Document, sb: &DocSidebar, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        self.spotlight(ui, doc, sb, false, p, out, hint);
        if let Some(n) = &doc.notice {
            self.notice_banner(ui, n, p, 14, out, hint);
        }
        if let Some(insight) = &doc.insight {
            self.insight_card(ui, insight, p, out, hint);
        }
        self.stats_strip(ui, doc, p, out, hint);
        if let Some(narrow) = &sb.narrow {
            self.facet_row(ui, narrow, p, out);
        }
        self.result_cards(ui, doc, p, out, hint);
    }

    /// The Find card. `big` is the opening screen's (taller box); otherwise the compact bar.
    #[allow(clippy::too_many_arguments)]
    fn spotlight(&mut self, ui: &mut egui::Ui, doc: &Document, sb: &DocSidebar, big: bool, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let find = doc.inputs.iter().find(|i| i.suggest);
        let folder = doc.inputs.iter().find(|i| !i.suggest);
        card(p, 22, if big { 20 } else { 14 })
            .stroke(Stroke::new(1.0, with_alpha(p.accent, 60)))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let w = ui.available_width();
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                if let Some(find) = find {
                    self.find_row(ui, doc, find, w, big, p, out, hint);
                }
                if let Some(folder) = folder {
                    self.folder_row(ui, sb, folder, w, p, out, hint);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    if !doc.matching.is_empty() {
                        self.pill_segmented(ui, &doc.matching, p, out, hint);
                    }
                    for c in &doc.chips {
                        self.chip(ui, c, p, out, hint);
                    }
                });
                self.extra_inputs(ui, doc, w, p, out, hint);
            });
    }

    /// Row 1: the big Find box (with its suggestions), how the text is read, the guide and the Search / Stop button.
    #[allow(clippy::too_many_arguments)]
    fn find_row(&mut self, ui: &mut egui::Ui, doc: &Document, find: &DocInput, w: f32, big: bool, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let h = if big { 56.0 } else { 44.0 };
        let primary = doc.buttons.first();
        let button_w = primary.map_or(0.0, |b| {
            ui.painter().layout_no_wrap(b.label.clone(), FontId::proportional(15.0), p.text).size().x + 44.0
        });
        let seg_w = if doc.reading.is_empty() { 0.0 } else { segmented_width(ui, &doc.reading, p) + 2.0 };
        let help_w = if find.help.is_some() { 36.0 } else { 0.0 };
        let controls = [seg_w, help_w, button_w].iter().filter(|x| **x > 0.0).sum::<f32>()
            + 10.0 * [seg_w, help_w, button_w].iter().filter(|x| **x > 0.0).count() as f32;
        let stacked = w - controls < 300.0;
        let box_w = if stacked { w } else { w - controls };
        let mut anchor = Rect::NOTHING;
        ui.allocate_ui_with_layout(Vec2::new(w, h), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            self.pill_keys(ui, find, out);
            anchor = self.text_box_with(ui, find, box_w, h, 34.0, p, out, hint);
            panels::search_icon(
                ui,
                Rect::from_center_size(Pos2::new(anchor.left() + 24.0, anchor.center().y), Vec2::splat(20.0)),
                "search",
                p.accent,
            );
            self.suggestion_pills(ui, find, anchor, p, out, hint);
            if !stacked {
                self.find_controls(ui, doc, find, primary, button_w, h, p, out, hint);
            }
        });
        if stacked {
            ui.allocate_ui_with_layout(Vec2::new(w, 44.0), Layout::left_to_right(Align::Center), |ui| {
                self.find_controls(ui, doc, find, primary, button_w.max(110.0), 44.0, p, out, hint);
            });
        }
        if let (Some(help), true) = (&find.help, self.doc.open.as_deref() == Some(format!("help:{}", find.id).as_str())) {
            self.help_popover(ui.ctx(), find, help, anchor, p, out);
        }
        if let Some(e) = &find.error {
            ui.add(egui::Label::new(RichText::new(format!("{}: {e}", find.label)).small().color(p.warn)).wrap());
        } else if let Some(n) = &find.note {
            ui.add(egui::Label::new(RichText::new(n).small().color(p.dim)).wrap());
        }
    }

    /// The reading choice, the guide button and the primary action beside the Find box.
    #[allow(clippy::too_many_arguments)]
    fn find_controls(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Document,
        find: &DocInput,
        primary: Option<&Entry>,
        button_w: f32,
        h: f32,
        p: &Palette,
        out: &mut Vec<Outcome>,
        hint: &mut Option<String>,
    ) {
        if !doc.reading.is_empty() {
            self.pill_segmented(ui, &doc.reading, p, out, hint);
        }
        if let Some(help) = &find.help {
            let key = format!("help:{}", find.id);
            let open = self.doc.open.as_deref() == Some(key.as_str());
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
            ui.painter().rect(
                rect,
                CornerRadius::same(18),
                if open { with_alpha(p.accent, 34) } else if resp.hovered() { p.raised } else { p.panel },
                Stroke::new(1.0, if open { with_alpha(p.accent, 150) } else { p.line }),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "?", FontId::proportional(15.0), if open { p.accent } else { p.dim });
            self.targets.push((help.link.clone(), rect));
            if resp.on_hover_text(format!("{}, with examples", help.title)).clicked() {
                self.doc.open = if open { None } else { Some(key) };
            }
        }
        if let Some(b) = primary {
            let stop = b.label.starts_with("Stop");
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(button_w, h.min(56.0)), Sense::click());
            let fill = if !b.enabled {
                with_alpha(p.dim, 60)
            } else if stop {
                p.warn
            } else {
                p.accent
            };
            ui.painter().rect_filled(
                rect,
                CornerRadius::same((h.min(56.0) / 2.0) as u8),
                if resp.hovered() && b.enabled { fill.gamma_multiply(1.12) } else { fill },
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                &b.label,
                FontId::proportional(15.0),
                if b.enabled { p.on_accent } else { p.dim },
            );
            self.targets.push((b.label.clone(), rect));
            let resp = resp.on_hover_text(b.hover_text());
            self.entry_click(&resp, b, out, hint);
        }
    }

    /// Row 2: the folder box (Browse inside it), the "+ Indexed folders" switch, the recent folders and their notes.
    #[allow(clippy::too_many_arguments)]
    fn folder_row(&mut self, ui: &mut egui::Ui, sb: &DocSidebar, folder: &DocInput, w: f32, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let chip_w = ui.painter().layout_no_wrap(sb.also_indexed.label.clone(), FontId::proportional(12.5), p.text).size().x + 24.0;
        let beside = w - chip_w - 10.0 >= 260.0;
        let box_w = if beside { w - chip_w - 10.0 } else { w };
        ui.allocate_ui_with_layout(Vec2::new(w, 40.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let rect = self.text_box_with(ui, folder, box_w, 40.0, 28.0, p, out, hint);
            panels::search_icon(
                ui,
                Rect::from_center_size(Pos2::new(rect.left() + 22.0, rect.center().y), Vec2::splat(18.0)),
                "folder",
                p.dim,
            );
            if beside {
                self.chip(ui, &sb.also_indexed, p, out, hint);
            }
        });
        let note = folder.error.as_ref().map(|e| (format!("{}: {e}", folder.label), p.warn)).or_else(|| folder.note.clone().map(|n| (n, p.dim)));
        if !beside || !folder.choices.is_empty() || note.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                if !beside {
                    self.chip(ui, &sb.also_indexed, p, out, hint);
                }
                if let Some((text, color)) = &note {
                    ui.label(RichText::new(text).small().color(*color));
                }
                if !folder.choices.is_empty() {
                    ui.label(RichText::new("Recent folders").small().color(p.dim));
                    for e in &folder.choices {
                        self.chip(ui, e, p, out, hint);
                    }
                }
            });
        }
    }

    /// One choice of a few as rounded segments in a rounded track (how Find is read, how its terms combine).
    pub(super) fn pill_segmented(&mut self, ui: &mut egui::Ui, entries: &[Entry], p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let widths: Vec<f32> = entries.iter().map(|e| segment_width(ui, &e.label, p) + 4.0).collect();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(widths.iter().sum::<f32>() + 8.0, 36.0), Sense::hover());
        ui.painter().rect(rect, CornerRadius::same(18), p.side, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
        let mut x = rect.left() + 4.0;
        for (e, w) in entries.iter().zip(&widths) {
            let r = Rect::from_min_size(Pos2::new(x, rect.top() + 4.0), Vec2::new(*w, 28.0));
            x += w;
            let resp = ui.interact(r, Id::new(("search-segment", &e.label)), Sense::click());
            self.targets.push((e.label.clone(), r));
            let on = e.checked == Some(true);
            if on {
                ui.painter().rect(r, CornerRadius::same(14), with_alpha(p.accent, 40), Stroke::new(1.0, with_alpha(p.accent, 150)), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(14), with_alpha(p.panel, 170));
            }
            ui.painter().with_clip_rect(r).text(
                r.center(),
                Align2::CENTER_CENTER,
                &e.label,
                FontId::proportional(13.0),
                if on { p.accent } else if resp.hovered() { p.text } else { p.dim },
            );
            let resp = resp.on_hover_text(e.hover_text());
            self.entry_click(&resp, e, out, hint);
        }
    }

    /// The three cards under the Find card on the opening screen.
    fn idle_cards(&mut self, ui: &mut egui::Ui, sb: &DocSidebar, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let w = ui.available_width();
        let stack = w < STACK_CARDS;
        let gap = 12.0;
        let cw = if stack { w } else { (w - 2.0 * gap) / 3.0 };
        let mut draw = |gui: &mut Gui, ui: &mut egui::Ui, which: usize| {
            ui.allocate_ui_with_layout(Vec2::new(cw, 0.0), Layout::top_down(Align::Min), |ui| {
                card(p, 18, 14).show(ui, |ui| {
                    ui.set_width(cw - 30.0);
                    ui.set_min_height(176.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    match which {
                        0 => {
                            ui.horizontal(|ui| {
                                caption(ui, "Recent searches", p);
                                if let Some(action) = sb.clear_recents {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let clear = ui.add(egui::Button::new(RichText::new("Clear all").small().color(p.dim)).frame(false));
                                        gui.targets.push(("Clear recent searches".into(), clear.rect));
                                        if clear.clicked() {
                                            out.push(Outcome::Action(action));
                                        }
                                    });
                                }
                            });
                            gui.recent_rows(ui, sb, CARD_ROWS, p, out);
                        }
                        1 => {
                            caption(ui, "Presets", p);
                            gui.preset_rows(ui, sb, CARD_ROWS, p, out, hint);
                        }
                        _ => {
                            caption(ui, "Fast index", p);
                            gui.index_body(ui, sb, p, out, hint);
                        }
                    }
                });
            });
        };
        if stack {
            for which in 0..3 {
                draw(self, ui, which);
            }
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for which in 0..3 {
                    draw(self, ui, which);
                }
            });
        }
    }

    /// Big figures of the finished search, the report button at the right and the run's summary line under them.
    fn stats_strip(&mut self, ui: &mut egui::Ui, doc: &Document, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let summary = doc.progress.as_ref().filter(|pr| pr.cancel.is_none()).map(|pr| pr.headline.as_str());
        if doc.stats.is_empty() && summary.is_none() && doc.buttons.len() < 2 {
            return;
        }
        card(p, 18, 14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 30.0;
                for (label, value) in &doc.stats {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(value).size(24.0).strong().color(p.text));
                        ui.label(RichText::new(label.to_uppercase()).size(10.0).color(p.dim));
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for b in doc.buttons.iter().skip(1).rev() {
                        self.doc_button(ui, b, p, out, hint, false);
                    }
                    if let Some(text) = summary {
                        ui.add(egui::Label::new(RichText::new(text).small().color(p.dim)).truncate());
                    }
                });
            });
        });
    }

    /// One menu per narrowing facet (file type, folder, date, text quality), how many files are shown and a way back.
    fn facet_row(&mut self, ui: &mut egui::Ui, narrow: &DocNarrow, p: &Palette, out: &mut Vec<Outcome>) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            ui.label(RichText::new(narrow.title.to_uppercase()).size(10.5).strong().color(p.dim));
            for section in &narrow.sections {
                let chosen = section.options.iter().filter(|o| o.on).count();
                let label = if chosen > 0 {
                    format!("{} · {chosen}", sentence_case(&section.title))
                } else {
                    sentence_case(&section.title)
                };
                let key = format!("facet:{}", section.title);
                self.drop_pill(ui, &key, &label, (chosen > 0).then_some(p.accent), 300.0, p, |gui, ui| {
                    gui.facet_options(ui, section, p, out);
                });
            }
            ui.label(RichText::new(format!("{} of {} {}", narrow.shown, narrow.total, narrow.noun)).small().color(p.dim));
            if let Some(action) = narrow.clear {
                let clear = ui.add(egui::Button::new(RichText::new("Clear").small().color(p.accent)).frame(false));
                self.targets.push(("Clear narrowing".into(), clear.rect));
                if clear.clicked() {
                    out.push(Outcome::Action(action));
                }
            }
        });
    }

    /// The options of one facet: pills for a short list (the date window), else check rows with live counts.
    fn facet_options(&mut self, ui: &mut egui::Ui, section: &DocNarrowSection, p: &Palette, out: &mut Vec<Outcome>) {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
        if section.pills {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for o in &section.options {
                    let e = Entry::new(o.label.clone(), "", o.action).checked(o.on);
                    self.chip(ui, &e, p, out, &mut None);
                }
            });
            return;
        }
        for o in &section.options {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
            let painter = ui.painter();
            if resp.hovered() {
                painter.rect_filled(rect, CornerRadius::same(8), p.raised);
            }
            let b = Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(14.0));
            painter.rect(
                b,
                CornerRadius::same(4),
                if o.on { p.accent } else { Color32::TRANSPARENT },
                Stroke::new(1.0, if o.on { p.accent } else { p.muted }),
                egui::StrokeKind::Inside,
            );
            if o.on {
                let c = b.center();
                let tick = Stroke::new(1.6, p.on_accent);
                painter.line_segment([c + Vec2::new(-3.5, 0.5), c + Vec2::new(-1.0, 3.0)], tick);
                painter.line_segment([c + Vec2::new(-1.0, 3.0), c + Vec2::new(3.5, -2.5)], tick);
            }
            let count = painter.layout_no_wrap(o.count.to_string(), FontId::monospace(11.5), p.dim);
            let count_w = count.size().x;
            painter.galley(Pos2::new(rect.right() - 8.0 - count_w, rect.center().y - count.size().y / 2.0), count, p.dim);
            painter
                .with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.right() - count_w - 16.0, rect.bottom())).intersect(ui.clip_rect()))
                .text(Pos2::new(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, &o.label, FontId::proportional(13.0), p.text);
            self.targets.push((o.label.clone(), rect));
            if resp.clicked() {
                out.push(Outcome::Action(o.action));
            }
        }
    }

    /// The result feed and the preview, placed by `page_layout` in what the page has left: both are cards that move by
    /// their grips (see `Gui::grip`), a narrow room stacks them and a short one shows the feed alone.
    fn result_cards(&mut self, ui: &mut egui::Ui, doc: &Document, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let left = ui.available_rect_before_wrap();
        let full = page_layout::room_for_cards(left, 0.0);
        if full.height() < 60.0 {
            return;
        }
        self.doc.room = Some(full);
        let split = page_layout::split(full, self.doc.shown, doc.detail.is_some());
        self.doc.movable = split.detail.is_some();
        if !self.doc.movable {
            self.doc.dragging = None;
        }
        // Each card is clipped to its own rectangle: a short window never paints a card over the status strip.
        let list = split.list;
        ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("doc-table"), |ui| {
            ui.set_clip_rect(list.expand2(Vec2::new(12.0, 0.0)).intersect(ui.clip_rect()));
            self.feed_card(ui, &doc.table, p, out, hint);
        });
        if let (Some(r), Some(d)) = (split.detail, &doc.detail) {
            ui.scope_builder(UiBuilder::new().max_rect(r).id_salt("doc-detail"), |ui| {
                // Room for the card's shadow at the sides and the top, none below the rectangle.
                ui.set_clip_rect(
                    Rect::from_min_max(r.min - Vec2::splat(12.0), Pos2::new(r.right() + 12.0, r.bottom())).intersect(ui.clip_rect()),
                );
                self.detail_card(ui, d, p, out, hint);
            });
        }
        if self.doc.movable {
            if let Some(gap) = split.splitter {
                self.splitter(ui, gap, full, split.stacked, p, out);
            }
        }
        self.drop_preview(ui.ctx(), full, p);
        ui.advance_cursor_after_rect(full);
    }
}

#[cfg(test)]
mod tests {
    use super::sentence_case;

    #[test]
    fn facet_titles_read_as_sentences() {
        assert_eq!(sentence_case("FILE TYPE"), "File type");
        assert_eq!(sentence_case("modified"), "Modified");
        assert_eq!(sentence_case(""), "");
    }
}
