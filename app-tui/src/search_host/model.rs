//! `ui::Document` (what the Search page shows) as JSON for the web page.
//!
//! Two rules keep the page thin. Every action of the document is replaced by a small number that indexes the
//! snapshot's action table (`Actions`), so the page never holds an action, only a number to send back. The two
//! large parts, the result rows and the full text of the selected file, are not in the snapshot: `bridge.rs` sends
//! them as diffs, and this module only converts one row and the text marks.

use crate::gpu_viewer::controller::UiAction;
use crate::gpu_viewer::editor::authoring::Card;
use crate::gpu_viewer::editor::session::Tone;
use crate::gpu_viewer::menu::{Entry, Item};
use crate::gpu_viewer::ui::*;
use serde_json::{json, Map, Value};

/// The actions of one snapshot, in the order they were met.
#[derive(Default)]
pub struct Actions {
    table: Vec<UiAction>,
}

impl Actions {
    /// The number that stands for `action` in this snapshot (the same action always gets the same number).
    pub fn id(&mut self, action: UiAction) -> usize {
        if let Some(i) = self.table.iter().position(|a| *a == action) {
            return i;
        }
        self.table.push(action);
        self.table.len() - 1
    }
    pub fn into_table(self) -> Vec<UiAction> {
        self.table
    }
}

pub(crate) fn tone(t: Tone) -> &'static str {
    match t {
        Tone::Title => "title",
        Tone::Normal => "normal",
        Tone::Dim => "dim",
        Tone::On => "on",
        Tone::Off => "off",
        Tone::Warn => "warn",
    }
}

pub(crate) fn opt<T>(v: &Option<T>, f: impl FnOnce(&T) -> Value) -> Value {
    v.as_ref().map_or(Value::Null, f)
}

pub(crate) fn entry(a: &mut Actions, e: &Entry) -> Value {
    json!({"label": e.label, "shortcut": e.shortcut, "action": a.id(e.action), "enabled": e.enabled, "reason": e.reason, "checked": e.checked})
}

pub(crate) fn entries(a: &mut Actions, list: &[Entry]) -> Value {
    Value::Array(list.iter().map(|e| entry(a, e)).collect())
}

/// UTF-16 offsets (the unit of a JavaScript string index) of byte offsets in `text`. An offset inside a character
/// moves to the next boundary; one past the end is the end.
pub fn utf16_offsets(text: &str, bytes: &[usize]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..bytes.len()).collect();
    order.sort_by_key(|i| bytes[*i]);
    let mut out = vec![0; bytes.len()];
    let mut chars = text.char_indices().peekable();
    let mut units = 0usize;
    for i in order {
        while let Some(&(at, c)) = chars.peek() {
            if at >= bytes[i] {
                break;
            }
            units += c.len_utf16();
            chars.next();
        }
        out[i] = units;
    }
    out
}

/// Byte ranges as UTF-16 ranges for the page.
pub fn utf16_marks(text: &str, marks: &[(usize, usize)]) -> Vec<[usize; 2]> {
    let flat: Vec<usize> = marks.iter().flat_map(|m| [m.0, m.1]).collect();
    let units = utf16_offsets(text, &flat);
    units.chunks(2).map(|p| [p[0], p[1]]).collect()
}

pub(crate) fn dock_item(a: &mut Actions, item: &DockItem) -> Value {
    match item {
        DockItem::Heading(t) => json!({"k": "heading", "text": t}),
        DockItem::Line { text, tone: t, action, focused, .. } => {
            json!({"k": "line", "text": text, "tone": tone(*t), "action": opt(action, |x| json!(a.id(*x))), "focused": focused})
        }
        DockItem::Field { label, value, tone: t, action, focused } => {
            json!({"k": "field", "label": label, "value": value, "tone": tone(*t), "action": opt(action, |x| json!(a.id(*x))), "focused": focused})
        }
        DockItem::Gap => json!({"k": "gap"}),
        DockItem::Chips { label, chips } => json!({"k": "chips", "label": label, "chips": entries(a, chips)}),
        DockItem::Segmented(list) => json!({"k": "segmented", "items": entries(a, list)}),
        DockItem::Pills(list) => json!({"k": "pills", "items": list.iter().map(|p| json!({"text": p.text, "tone": tone(p.tone), "action": opt(&p.action, |x| json!(a.id(*x))), "selected": p.selected})).collect::<Vec<_>>()}),
        // Search draws nothing else; a page that meets one says so instead of hiding it.
        _ => json!({"k": "unsupported"}),
    }
}

fn dock_items(a: &mut Actions, items: &[DockItem]) -> Value {
    Value::Array(items.iter().map(|i| dock_item(a, i)).collect())
}

fn card(a: &mut Actions, c: &Card) -> Value {
    json!({"id": c.id, "title": c.title, "tag": c.tag, "tagTone": tone(c.tag_tone), "folded": c.folded, "items": dock_items(a, &c.items)})
}

fn help(h: &DocHelp) -> Value {
    json!({"link": h.link, "title": h.title, "intro": h.intro, "sections": h.sections.iter().map(|s| json!({"title": s.title, "rows": s.rows.iter().map(|r| json!({"code": r.code, "text": r.text, "example": r.example})).collect::<Vec<_>>()})).collect::<Vec<_>>()})
}

fn input(a: &mut Actions, i: &DocInput) -> Value {
    json!({
        "id": i.id, "label": i.label, "text": i.text, "hint": i.hint, "error": i.error, "note": i.note,
        "submit": opt(&i.submit, |x| json!(a.id(*x))), "commitOnBlur": i.commit_on_blur, "grow": i.grow,
        "trailing": opt(&i.trailing, |e| entry(a, e)), "help": opt(&i.help, help), "choices": entries(a, &i.choices), "suggest": i.suggest,
    })
}

fn inputs(a: &mut Actions, list: &[DocInput]) -> Value {
    Value::Array(list.iter().map(|i| input(a, i)).collect())
}

fn narrow(a: &mut Actions, n: &DocNarrow) -> Value {
    json!({
        "title": n.title, "noun": n.noun, "shown": n.shown, "total": n.total, "clear": opt(&n.clear, |x| json!(a.id(*x))),
        "sections": n.sections.iter().map(|s| json!({"title": sentence_case(&s.title), "pills": s.pills, "options": s.options.iter().map(|o| json!({"label": o.label, "count": o.count, "on": o.on, "action": a.id(o.action)})).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "sliders": n.sliders.iter().map(|s| json!({"id": s.id, "label": s.label, "value": s.value, "min": s.min, "max": s.max, "step": s.step, "decimals": s.decimals, "unit": s.unit, "freeAtMax": s.free_at_max, "active": s.active})).collect::<Vec<_>>(),
    })
}

fn sidebar(a: &mut Actions, s: &DocSidebar) -> Value {
    json!({
        "recents": s.recent_searches.iter().map(|r| json!({"label": r.label, "action": a.id(r.action), "remove": a.id(r.remove)})).collect::<Vec<_>>(),
        "clearRecents": opt(&s.clear_recents, |x| json!(a.id(*x))),
        "indexState": s.index_state, "indexName": s.index_name, "indexDetail": s.index_detail,
        "narrow": opt(&s.narrow, |n| narrow(a, n)),
        "idle": s.idle,
        "presets": s.presets.iter().map(|p| json!({"label": p.label, "apply": a.id(p.apply), "delete": a.id(p.delete)})).collect::<Vec<_>>(),
        "savePreset": a.id(s.save_preset),
        "indexActions": entries(a, &s.index_actions),
        "alsoIndexed": entry(a, &s.also_indexed),
        "indexFiles": s.index_files, "indexBuilding": s.index_building,
    })
}

fn detail(a: &mut Actions, d: &DocDetail, text: Option<u64>) -> Value {
    json!({
        "title": d.title, "subtitle": d.subtitle,
        "signals": d.signals.iter().map(|s| json!({"label": s.label, "fraction": s.fraction, "hint": s.hint, "primary": s.primary})).collect::<Vec<_>>(),
        "notes": d.notes.iter().map(|n| json!({"text": n.text, "hint": n.hint})).collect::<Vec<_>>(),
        "actions": entries(a, &d.actions),
        "related": dock_items(a, &d.related),
        "matches": opt(&d.match_navigation, |m| json!({"current": m.current, "total": m.total, "previous": a.id(m.previous), "next": a.id(m.next)})),
        "scrollToLine": d.scroll_to_line, "scrollRequest": d.scroll_request,
        "blocks": d.blocks.iter().map(|b| json!({"number": b.number, "before": b.before, "text": b.text, "after": b.after, "marks": utf16_marks(&b.text, &b.marks), "tags": b.tags})).collect::<Vec<_>>(),
        "empty": d.empty,
        "text": text,
    })
}

/// One result row. The row's own actions stay in the host: the page sends the row's number back (`bridge.rs`).
pub fn row(r: &DocRow) -> Value {
    json!({
        "cells": r.cells, "sub": r.sub, "badge": r.badge,
        "cue": opt(&r.cue, |c| json!({"text": c.text, "hint": c.hint})),
        "snippets": r.snippets.iter().map(|s| json!({"line": s.line, "text": s.text, "marks": utf16_marks(&s.text, &s.marks)})).collect::<Vec<_>>(),
        "openable": r.open.is_some(),
    })
}

/// The typed-value card (a setting being edited, a preset's name): its rows and the two actions.
pub fn value_card(a: &mut Actions, c: &ValueCard) -> Value {
    let rows = c.rows.iter().map(|r| match r {
        CardRow::Field { label, text, index, unit } => json!({"k": "field", "label": label, "text": text, "index": index, "unit": unit}),
        CardRow::Text(t) => json!({"k": "text", "text": t}),
        CardRow::Toggle { label, on, action } => json!({"k": "toggle", "label": label, "on": on, "action": a.id(*action)}),
        CardRow::Select { label, selected, options } => json!({"k": "select", "label": label, "selected": selected, "options": options.iter().map(|(l, x)| json!({"label": l, "action": a.id(*x)})).collect::<Vec<_>>()}),
        CardRow::Choice { label, detail, action, current } => json!({"k": "choice", "label": label, "detail": detail, "action": a.id(*action), "current": current}),
    });
    json!({"title": c.title, "tag": c.tag, "rows": rows.collect::<Vec<_>>(), "applyLabel": c.apply_label, "apply": a.id(c.apply), "cancel": a.id(c.cancel)})
}

/// A menu's items: entries, separators and headings.
pub fn menu_items(a: &mut Actions, items: &[Item]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|i| match i {
                Item::Entry(e) => json!({"k": "entry", "entry": entry(a, e)}),
                Item::Separator => json!({"k": "sep"}),
                Item::Heading(t) => json!({"k": "heading", "text": t}),
            })
            .collect(),
    )
}

/// The text of the selected file: its content and the match marks as UTF-16 ranges.
pub fn text(t: &DocText) -> Value {
    json!({"content": &*t.content, "marks": utf16_marks(&t.content, &t.marks)})
}

/// Everything about the document except its rows and the full text. `selected` is the highlighted row, `text_id` the
/// number of the text message that holds the selected file's text.
pub fn document(d: &Document, a: &mut Actions, selected: Option<usize>, text_id: Option<u64>) -> Value {
    let mut o = Map::new();
    o.insert("header".into(), opt(&d.header, |h| json!({"eyebrow": h.eyebrow, "title": h.title, "subtitle": h.subtitle})));
    o.insert("sidebar".into(), opt(&d.sidebar, |s| sidebar(a, s)));
    o.insert("inputs".into(), inputs(a, &d.inputs));
    o.insert("extraInputs".into(), inputs(a, &d.extra_inputs));
    o.insert("buttons".into(), entries(a, &d.buttons));
    o.insert("chips".into(), entries(a, &d.chips));
    o.insert("reading".into(), entries(a, &d.reading));
    o.insert("matching".into(), entries(a, &d.matching));
    o.insert("notice".into(), opt(&d.notice, |n| json!({"text": n.text, "tone": tone(n.tone), "actions": entries(a, &n.actions)})));
    o.insert(
        "progress".into(),
        opt(&d.progress, |p| {
            json!({
                "fraction": p.fraction, "headline": p.headline, "detail": p.detail,
                "active": p.active.iter().map(|(n, s)| json!({"name": n, "status": s})).collect::<Vec<_>>(),
                "metrics": p.metrics.iter().map(|(k, v)| json!({"label": k, "value": v})).collect::<Vec<_>>(),
                "cancel": opt(&p.cancel, |e| entry(a, e)),
            })
        }),
    );
    o.insert("stats".into(), Value::Array(d.stats.iter().map(|(k, v)| json!({"label": k, "value": v})).collect()));
    o.insert(
        "table".into(),
        json!({
            "title": d.table.title,
            "chips": d.table.chips.iter().map(|c| json!({"label": c.label, "remove": a.id(c.remove)})).collect::<Vec<_>>(),
            "filter": opt(&d.table.filter, |f| input(a, f)),
            "columns": d.table.columns.iter().map(|c| json!({"title": c.title, "width": c.width, "right": c.right, "sort": opt(&c.sort, |x| json!(a.id(*x))), "sorted": c.sorted})).collect::<Vec<_>>(),
            "emptyTitle": d.table.empty_title, "emptyBody": d.table.empty_body,
            "selected": selected,
        }),
    );
    o.insert("detail".into(), opt(&d.detail, |x| detail(a, x, text_id)));
    o.insert(
        "panels".into(),
        Value::Array(
            d.panels
                .iter()
                .map(|p| {
                    json!({"label": p.label, "badge": p.badge, "progress": p.progress, "inputs": inputs(a, &p.inputs), "chips": entries(a, &p.chips), "cards": p.cards.iter().map(|c| card(a, c)).collect::<Vec<_>>()})
                })
                .collect(),
        ),
    );
    o.insert("modal".into(), opt(&d.modal, |m| json!({"card": card(a, &m.card), "close": a.id(m.close)})));
    o.insert(
        "ribbon".into(),
        opt(&d.ribbon, |r| json!({"state": r.state, "tone": tone(r.tone), "facts": r.facts, "progress": r.progress.as_ref().map(|(l, f)| json!({"label": l, "fraction": f})), "warning": r.warning})),
    );
    o.insert("insight".into(), opt(&d.insight, |i| json!({"title": i.title, "chips": entries(a, &i.chips), "items": dock_items(a, &i.items)})));
    Value::Object(o)
}

/// "FILE TYPE" as "File type" (the facet buttons of the Narrow row).
fn sentence_case(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut chars = lower.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn facet_titles_read_as_sentences() {
        assert_eq!(super::sentence_case("FILE TYPE"), "File type");
        assert_eq!(super::sentence_case("modified"), "Modified");
        assert_eq!(super::sentence_case(""), "");
    }

    use super::*;

    #[test]
    fn byte_offsets_become_utf16_offsets() {
        // "é" is 2 bytes and 1 unit; "😀" is 4 bytes and 2 units.
        let t = "aé😀b";
        assert_eq!(utf16_offsets(t, &[0, 1, 3, 7, 8]), [0, 1, 2, 4, 5]);
        assert_eq!(utf16_marks(t, &[(7, 8), (1, 3)]), [[4, 5], [1, 2]], "unsorted marks keep their order");
        assert_eq!(utf16_offsets(t, &[2]), [2], "an offset inside a character moves to the next boundary");
        assert_eq!(utf16_offsets(t, &[99]), [5], "past the end is the end");
        assert_eq!(utf16_offsets("", &[0, 3]), [0, 0]);
    }

    #[test]
    fn one_action_has_one_number() {
        use crate::gpu_viewer::controller::Command;
        let mut a = Actions::default();
        let (x, y) = (UiAction::Quit, UiAction::Command(Command::TogglePause));
        assert_eq!((a.id(x), a.id(y), a.id(x)), (0, 1, 0));
        assert_eq!(a.into_table(), [x, y]);
    }
}
