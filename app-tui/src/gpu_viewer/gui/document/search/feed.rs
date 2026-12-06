//! The Search page's result feed (one card per file with its matching lines, virtualised) and the floating run
//! capsule (headline, rate, Stop and every file still being read). Data comes from `DocTable` / `DocProgress`
//! unchanged, so the row cache, the scroll-to-selected logic and the per-file progress contract stay as before.
use super::super::super::{theme::Palette, with_alpha, Gui};
use super::super::{empty_state, relevance_fraction, RIBBON_H};
use super::card;
use crate::gpu_viewer::{
    menu::{Entry, Outcome},
    ui::{DocProgress, DocSnippet, DocTable},
};
use egui::{
    text::{LayoutJob, TextWrapping},
    Align, Align2, CornerRadius, FontId, Id, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke,
    TextFormat, UiBuilder, Vec2,
};

/// Height of one result card with the gap under it. Fixed so `show_rows` can virtualise and a scroll-to-selected
/// lands on the right card (the same rule `ROW_H` follows for the old table).
pub(super) const FEED_H: f32 = 112.0;

/// A matching line as a layout job: the text dim, the matched ranges lit on the warning tint, cut at `max_w`.
fn snippet_job(s: &DocSnippet, p: &Palette, max_w: f32) -> LayoutJob {
    let font = FontId::monospace(12.0);
    let plain = TextFormat { font_id: font.clone(), color: p.dim, ..Default::default() };
    let hot = TextFormat { font_id: font, color: p.text, background: with_alpha(p.warn, 90), ..Default::default() };
    let mut job = LayoutJob { wrap: TextWrapping::truncate_at_width(max_w), ..Default::default() };
    let mut at = 0;
    for &(a, b) in &s.marks {
        if a < at || b <= a || b > s.text.len() || !s.text.is_char_boundary(a) || !s.text.is_char_boundary(b) {
            continue;
        }
        if a > at {
            job.append(&s.text[at..a], 0.0, plain.clone());
        }
        job.append(&s.text[a..b], 0.0, hot.clone());
        at = b;
    }
    if at < s.text.len() {
        job.append(&s.text[at..], 0.0, plain);
    }
    job
}

impl Gui {
    /// The feed card: the title (the grip while both cards show), the active narrowing as removable pills, Sort and
    /// the name filter, then one card per result.
    pub(super) fn feed_card(&mut self, ui: &mut egui::Ui, t: &DocTable, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        card(p, 18, 0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height());
            let full = ui.max_rect();
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_size(full.min + Vec2::new(16.0, 12.0), Vec2::new(full.width() - 32.0, 34.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        if self.doc.movable {
                            let (dots, _) = ui.allocate_exact_size(Vec2::new(12.0, 24.0), Sense::hover());
                            let title = ui.add(egui::Label::new(RichText::new(&t.title).strong().size(14.0)).selectable(false));
                            self.grip(ui, dots.union(title.rect), dots, false, p, out);
                        } else {
                            ui.label(RichText::new(&t.title).strong().size(14.0));
                        }
                        let filter_w = (ui.available_width() * 0.4).clamp(120.0, 240.0);
                        let sort_w = if t.columns.iter().any(|c| c.sort.is_some()) { 150.0 } else { 0.0 };
                        if !t.chips.is_empty() {
                            ui.add_space(8.0);
                            let room = ui.available_width() - filter_w - sort_w - 30.0;
                            self.table_chips(ui, t, room, p, out);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(f) = &t.filter {
                                self.text_box(ui, f, filter_w, 30.0, p, out, hint);
                            }
                            if sort_w > 0.0 {
                                self.sort_menu(ui, t, p, out);
                            }
                        });
                    });
                },
            );
            let body = Rect::from_min_max(Pos2::new(full.left(), full.top() + 56.0), Pos2::new(full.right(), full.bottom() - 4.0));
            if t.rows.is_empty() {
                empty_state(ui, body, &t.empty_title, &t.empty_body, p);
                return;
            }
            let selected = t.rows.iter().position(|r| r.selected);
            let mut scroll = egui::ScrollArea::vertical().id_salt("doc-rows").auto_shrink([false, false]);
            if selected != self.doc.selected {
                // A selection moved by the keyboard (or a new run) comes into view.
                if let Some(i) = selected {
                    let (offset, height) = self.doc.scroll;
                    let top = i as f32 * FEED_H;
                    if top < offset {
                        scroll = scroll.vertical_scroll_offset(top);
                    } else if height > 0.0 && top + FEED_H > offset + height {
                        scroll = scroll.vertical_scroll_offset(top + FEED_H - height);
                    }
                }
                self.doc.selected = selected;
            }
            let shown = ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                // `show_rows` places card i at i * (FEED_H + item spacing): the spacing is zero before it is called.
                ui.spacing_mut().item_spacing.y = 0.0;
                scroll.show_rows(ui, FEED_H, t.rows.len(), |ui, range| {
                    for i in range {
                        self.feed_row(ui, t, i, p, out);
                    }
                })
            });
            let so = shown.inner;
            self.doc.scroll = (so.state.offset.y, so.inner_rect.height());
        });
    }

    /// Sort by one of the table's sortable columns; the current one shows its direction.
    fn sort_menu(&mut self, ui: &mut egui::Ui, t: &DocTable, p: &Palette, out: &mut Vec<Outcome>) {
        let current = t.columns.iter().find(|c| c.sorted.is_some());
        let label = current.map_or_else(|| "Sort".to_string(), |c| format!("Sort · {}", c.title));
        self.drop_pill(ui, "sort", &label, None, 230.0, p, |gui, ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for c in t.columns.iter().filter(|c| c.sort.is_some()) {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), p.raised);
                }
                let text = match c.sorted {
                    Some(true) => format!("{} · ascending", c.title),
                    Some(false) => format!("{} · descending", c.title),
                    None => c.title.clone(),
                };
                ui.painter().text(
                    Pos2::new(rect.left() + 10.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(13.0),
                    if c.sorted.is_some() { p.accent } else { p.text },
                );
                gui.targets.push((format!("Sort by {}", c.title), rect));
                if resp.clicked() {
                    if let Some(a) = c.sort {
                        out.push(Outcome::Action(a));
                    }
                }
            }
        });
    }

    /// One result: type tile, name, folder, up to two matching lines, the figures and the relevance ring.
    fn feed_row(&mut self, ui: &mut egui::Ui, t: &DocTable, i: usize, p: &Palette, out: &mut Vec<Outcome>) {
        let row = &t.rows[i];
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), FEED_H), Sense::click());
        if i < 400 {
            self.targets.push((format!("row {}", row.cells.first().map_or("", String::as_str)), rect));
        }
        let card_rect = Rect::from_min_max(Pos2::new(rect.left() + 12.0, rect.top() + 4.0), Pos2::new(rect.right() - 12.0, rect.bottom() - 4.0));
        let painter = ui.painter().clone();
        let (fill, stroke) = if row.selected {
            (with_alpha(p.accent, 30), Stroke::new(1.5, with_alpha(p.accent, 170)))
        } else if resp.hovered() {
            (p.raised, Stroke::new(1.0, with_alpha(p.accent, 90)))
        } else {
            (with_alpha(p.raised, 120), Stroke::new(1.0, p.line))
        };
        painter.rect(card_rect, CornerRadius::same(14), fill, stroke, egui::StrokeKind::Inside);
        // The type tile.
        let tile = Rect::from_min_size(card_rect.min + Vec2::new(14.0, 14.0), Vec2::splat(44.0));
        painter.rect_filled(tile, CornerRadius::same(12), with_alpha(p.accent, 30));
        painter.with_clip_rect(tile).text(
            tile.center(),
            Align2::CENTER_CENTER,
            row.badge.as_deref().unwrap_or("FILE"),
            FontId::monospace(11.0),
            p.accent,
        );
        // The figures at the right: matches, size, modified date; the relevance ring beyond them.
        let relevance = t
            .columns
            .iter()
            .position(|c| c.title == "Relevance")
            .and_then(|k| row.cells.get(k).and_then(|cell| relevance_fraction(&t.columns[k].title, cell).map(|f| (f, cell.clone()))));
        let mut right = card_rect.right() - 16.0;
        if let Some((fraction, label)) = &relevance {
            let c = Pos2::new(right - 20.0, card_rect.center().y);
            painter.circle_stroke(c, 17.0, Stroke::new(3.0, p.line));
            let steps = (36.0 * fraction).ceil() as usize;
            if steps > 0 {
                let points: Vec<Pos2> = (0..=steps)
                    .map(|k| {
                        let a = (-90.0 + 360.0 * fraction * k as f32 / steps as f32).to_radians();
                        c + Vec2::new(a.cos(), a.sin()) * 17.0
                    })
                    .collect();
                painter.add(Shape::line(points, Stroke::new(3.0, p.accent)));
            }
            painter.text(c, Align2::CENTER_CENTER, label, FontId::monospace(10.0), p.text);
            ui.interact(Rect::from_center_size(c, Vec2::splat(40.0)), Id::new(("feed-ring", i)), Sense::hover())
                .on_hover_text("Relevance: how well this file answers the search");
            right -= 52.0;
        }
        let matches = row.cells.get(1).map_or(String::new(), |n| format!("{n} {}", if n == "1" { "match" } else { "matches" }));
        let date = row.cells.get(3).map_or("", |m| m.split_whitespace().next().unwrap_or(""));
        let figures = [
            (matches, FontId::proportional(13.0), p.text, 16.0),
            (row.cells.get(2).cloned().unwrap_or_default(), FontId::monospace(11.5), p.dim, 38.0),
            (date.to_string(), FontId::monospace(11.5), p.dim, 56.0),
        ];
        let mut figure_w: f32 = 0.0;
        for (text, font, color, dy) in figures {
            let g = painter.layout_no_wrap(text, font, color);
            figure_w = figure_w.max(g.size().x);
            painter.galley(Pos2::new(right - g.size().x, card_rect.top() + dy), g, color);
        }
        // Name, folder and the matching lines, kept left of the figures.
        let x0 = tile.right() + 14.0;
        let x1 = (right - figure_w - 18.0).max(x0 + 40.0);
        let left = painter.with_clip_rect(Rect::from_min_max(Pos2::new(x0, card_rect.top()), Pos2::new(x1, card_rect.bottom())).intersect(painter.clip_rect()));
        let name = row.cells.first().cloned().unwrap_or_default();
        let g = left.layout_no_wrap(name, FontId::proportional(14.5), p.text);
        let name_w = g.size().x;
        left.galley(Pos2::new(x0, card_rect.top() + 12.0), g, p.text);
        if let Some(cue) = &row.cue {
            let g = left.layout_no_wrap(cue.text.clone(), FontId::proportional(10.5), p.dim);
            let pill = Rect::from_min_size(Pos2::new(x0 + name_w + 10.0, card_rect.top() + 12.0), g.size() + Vec2::new(10.0, 4.0));
            if pill.right() < x1 {
                left.rect(pill, CornerRadius::same(5), with_alpha(p.muted, 30), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
                left.galley(pill.min + Vec2::new(5.0, 2.0), g, p.dim);
                ui.interact(pill, Id::new(("feed-cue", i)), Sense::hover()).on_hover_text(&cue.hint);
            }
        }
        left.text(Pos2::new(x0, card_rect.top() + 33.0), Align2::LEFT_TOP, &row.sub, FontId::proportional(11.5), p.dim);
        for (k, snippet) in row.snippets.iter().take(2).enumerate() {
            let y = card_rect.top() + 54.0 + 18.0 * k as f32;
            left.text(Pos2::new(x0, y + 1.0), Align2::LEFT_TOP, format!("L{}", snippet.line), FontId::monospace(10.5), p.muted);
            let g = left.layout_job(snippet_job(snippet, p, (x1 - x0 - 40.0).max(20.0)));
            left.galley(Pos2::new(x0 + 40.0, y), g, p.dim);
        }
        if resp.clicked() || resp.secondary_clicked() {
            out.push(Outcome::Action(row.select));
        }
        if resp.double_clicked() {
            if let Some(a) = row.open {
                out.push(Outcome::Action(a));
            }
        }
        if resp.secondary_clicked() {
            self.doc.pending_menu = resp.interact_pointer_pos();
        }
    }

    /// The run capsule: a thin line along the page's top, and over its bottom edge the headline, rate / time left /
    /// elapsed, Stop, the metrics and EVERY file still being read with its own status (the list scrolls when long).
    pub(super) fn run_capsule(&mut self, ctx: &egui::Context, area: Rect, pr: &DocProgress, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let line = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("search-run-line")));
        let track = Rect::from_min_size(area.min, Vec2::new(area.width(), 3.0));
        line.rect_filled(track, 0.0, with_alpha(p.line, 160));
        match pr.fraction {
            Some(f) => line.rect_filled(Rect::from_min_size(track.min, Vec2::new(track.width() * f.clamp(0.0, 1.0), 3.0)), 0.0, p.accent),
            None => {
                let t = ctx.input(|i| i.time) as f32;
                let at = track.width() * (t * 0.35).fract();
                line.rect_filled(
                    Rect::from_min_max(Pos2::new(track.left() + at, track.top()), Pos2::new((track.left() + at + track.width() * 0.2).min(track.right()), track.bottom())),
                    0.0,
                    p.accent,
                )
            }
        };
        let width = (area.width() - 24.0).clamp(300.0, 660.0);
        egui::Area::new(Id::new("search-capsule"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fade_in(false)
            .fixed_pos(Pos2::new(area.center().x, area.bottom() - RIBBON_H - 6.0))
            .show(ctx, |ui| {
                card(p, 24, 14).fill(with_alpha(p.panel, 246)).show(ui, |ui| {
                    ui.set_width(width - 28.0);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(p.accent));
                        ui.add(egui::Label::new(RichText::new(&pr.headline).strong().size(13.5).color(p.text)).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(c) = &pr.cancel {
                                self.capsule_stop(ui, c, p, out, hint);
                            }
                            if let Some(f) = pr.fraction {
                                ui.label(RichText::new(format!("{:.0}%", f * 100.0)).monospace().color(p.accent));
                            }
                        });
                    });
                    if !pr.detail.is_empty() {
                        ui.label(RichText::new(&pr.detail).small().color(p.dim));
                    }
                    if !pr.metrics.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 18.0;
                            for (label, value) in &pr.metrics {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(RichText::new(value).strong().size(14.0).color(p.text));
                                    ui.label(RichText::new(label.to_lowercase()).size(10.0).color(p.dim));
                                });
                            }
                        });
                    }
                    if !pr.active.is_empty() {
                        ui.add(egui::Separator::default().spacing(4.0));
                        egui::ScrollArea::vertical().id_salt("capsule-active").max_height(184.0).auto_shrink([false, true]).show(ui, |ui| {
                            for (name, status) in &pr.active {
                                let row = ui.horizontal(|ui| {
                                    ui.add(egui::Spinner::new().size(10.0).color(p.accent));
                                    ui.add(egui::Label::new(RichText::new(name).monospace().size(11.5).color(p.text)).truncate());
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(status).small().color(p.dim));
                                    });
                                });
                                self.targets.push((format!("in flight {name}"), row.response.rect));
                            }
                        });
                    }
                });
            });
        // The capsule shows live numbers and spinners: keep the frames coming even while no input arrives.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    fn capsule_stop(&mut self, ui: &mut egui::Ui, e: &Entry, p: &Palette, out: &mut Vec<Outcome>, hint: &mut Option<String>) {
        let g = ui.painter().layout_no_wrap(e.label.clone(), FontId::proportional(13.0), p.on_accent);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 28.0, 28.0), Sense::click());
        ui.painter().rect_filled(rect, CornerRadius::same(14), if resp.hovered() { p.warn.gamma_multiply(1.12) } else { p.warn });
        ui.painter().galley(rect.center() - g.size() / 2.0, g, p.on_accent);
        self.targets.push((e.label.clone(), rect));
        let resp = resp.on_hover_text(e.hover_text());
        self.entry_click(&resp, e, out, hint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;
    use crate::gpu_viewer::gui::theme::palette;

    /// The text of a section.
    fn part<'a>(j: &'a LayoutJob, s: &egui::text::LayoutSection) -> &'a str {
        &j.text[s.byte_range.start.0..s.byte_range.end.0]
    }

    fn job(text: &str, marks: Vec<(usize, usize)>) -> LayoutJob {
        let s = DocSnippet { line: 1, text: text.into(), marks };
        snippet_job(&s, &palette(true), 400.0)
    }

    #[test]
    fn marked_ranges_become_highlighted_sections_and_the_rest_stays_plain() {
        let j = job("torque the bolt twice", vec![(11, 15)]);
        let parts: Vec<(&str, bool)> = j.sections.iter().map(|s| (part(&j, s), s.format.background != Color32::TRANSPARENT)).collect();
        assert_eq!(parts, vec![("torque the ", false), ("bolt", true), (" twice", false)]);
    }

    #[test]
    fn bad_ranges_are_ignored_not_panicked_on() {
        // Past the end, empty, backwards, overlapping the previous mark and inside a multi-byte character.
        let j = job("a\u{e9}b bolt", vec![(2, 3), (40, 50), (6, 6), (5, 9), (6, 8), (0, 1)]);
        assert_eq!(j.text, "a\u{e9}b bolt");
        assert!(j.sections.iter().any(|s| part(&j, s) == "bolt"));
    }
}
