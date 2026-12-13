//! What a workbench page (Bushing, Eccentric Bushing, Preload Analysis) shows (`ui::Workbench`, the menus, the value card and the status line) as JSON.
//!
//! The rules are Search's (`search_host::model`): every action becomes a small number indexing the snapshot's action
//! table (`Actions`), so the page never holds an action; the dock items it has in common with Search are converted by
//! that module, this one adds the result kinds Bushing uses (verdict, figures, stats, bars, plot, tables).

use crate::gpu_viewer::editor::authoring::Card;
use crate::gpu_viewer::controller::UiAction;
use crate::gpu_viewer::editor::bushing::BushingAct;
use crate::gpu_viewer::editor::eccentric::EccentricAct;
use crate::gpu_viewer::editor::lug::LugAct;
use crate::gpu_viewer::editor::preload::PreloadAct;
use crate::gpu_viewer::editor::session::EditorAction;
use crate::gpu_viewer::editor::vessel::VesselAct;
use crate::gpu_viewer::menu::{Item, Menu};
use crate::gpu_viewer::page::{Cell, DockTable};
use crate::gpu_viewer::ui::*;
use crate::toolboxes::bushing::model::{FieldRow, NumberTarget};
use crate::toolboxes::eccentric_bushing::model::FieldRow as EccentricRow;
use crate::toolboxes::preload_analysis::model::FieldRow as PreloadRow;
use crate::toolboxes::lug_analysis::model::FieldRow as LugRow;
use crate::toolboxes::pressure_vessel::model::FieldRow as VesselRow;
use crate::search_host::model::{dock_item as shared_dock_item, entries, entry, opt, tone, Actions};
use serde_json::{json, Value};

fn plot(p: &Plot) -> Value {
    json!({
        "xLabel": p.x_label, "yLabel": p.y_label,
        "series": p.series.iter().map(|s| json!({"label": s.label, "points": s.points, "color": s.color, "dashed": s.dashed})).collect::<Vec<_>>(),
        "bands": p.bands.iter().map(|b| json!({"x0": b.x0, "x1": b.x1, "label": b.label})).collect::<Vec<_>>(),
        "marks": p.marks.iter().map(|m| json!({"at": m.at, "text": m.text, "color": m.color})).collect::<Vec<_>>(),
    })
}

fn cell(a: &mut Actions, c: &Cell) -> Value {
    match c {
        // A typed cell of the requirements table: the page draws an edit box, as for an input row.
        Cell::Text { text, tone: t, action: Some(x @ UiAction::Editor(EditorAction::Vessel(VesselAct::Edit(_)))), editing } => json!({"k": "edit", "text": text, "tone": tone(*t), "action": a.id(*x), "editing": editing, "kind": field_kind(&Some(*x)).0}),
        Cell::Text { text, tone: t, action, editing } => json!({"k": "text", "text": text, "tone": tone(*t), "action": opt(action, |x| json!(a.id(*x))), "editing": editing}),
        Cell::Wall { text, value, current, max, tone: t } => json!({"k": "wall", "text": text, "value": value, "current": current, "max": max, "tone": tone(*t)}),
        Cell::Chip { text, tone: t } => json!({"k": "chip", "text": text, "tone": tone(*t)}),
        Cell::Button { text, action } => json!({"k": "button", "text": text, "action": a.id(*action)}),
    }
}

fn table(a: &mut Actions, t: &DockTable) -> Value {
    json!({
        "k": "table",
        "columns": t.columns.iter().map(|c| json!({"title": c.title, "right": c.right, "optional": c.optional})).collect::<Vec<_>>(),
        "rows": t.rows.iter().map(|r| json!({"governing": r.governing, "cells": r.cells.iter().map(|c| cell(a, c)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "footer": t.footer, "footerTone": t.footer_tone.map(tone), "hint": t.hint,
        "add": opt(&t.add, |(label, act)| json!({"text": label, "action": a.id(*act)})),
    })
}

/// How the page draws a field and what a click or an edit of it does: `number` and `text` are typed into (the page's
/// own edit box; `pick` adds a picker button, the same action the native window runs on a click), `pick` alone opens
/// a picker, `cycle` steps through its choices, `advanced` folds the advanced inputs, `static` is a plain figure.
fn field_kind(action: &Option<UiAction>) -> (&'static str, bool) {
    match action {
        None => ("static", false),
        Some(UiAction::Editor(EditorAction::Eccentric(EccentricAct::Row(row)))) => match row {
            EccentricRow::Number(_) => ("number", false),
            EccentricRow::AdvancedSection => ("advanced", false),
            _ => ("cycle", false),
        },
        Some(UiAction::Editor(EditorAction::Preload(PreloadAct::Row(row)))) => match row {
            PreloadRow::Number(_) => ("number", false),
            PreloadRow::AdvancedSection => ("advanced", false),
            PreloadRow::OpenBoltPicker | PreloadRow::OpenTemplatePicker => ("pick", false),
            _ => ("cycle", false),
        },
        Some(UiAction::Editor(EditorAction::Bushing(act))) => match act {
            BushingAct::Row(FieldRow::Number(NumberTarget::BoreDia | NumberTarget::IdBushing | NumberTarget::Friction)) => ("number", true),
            BushingAct::Row(FieldRow::Number(_)) | BushingAct::EdgeCv(_) => ("number", false),
            BushingAct::Row(FieldRow::Tol(_)) => ("text", false),
            BushingAct::Row(FieldRow::OpenHousingMaterialPicker | FieldRow::OpenBushingMaterialPicker) => ("pick", false),
            BushingAct::Row(FieldRow::AdvancedSection) => ("advanced", false),
            _ => ("cycle", false),
        },
        Some(UiAction::Editor(EditorAction::Lug(LugAct::Row(row)))) => match row {
            LugRow::Number(_) => ("number", false),
            LugRow::OpenMaterialPicker | LugRow::OpenBushingMaterialPicker | LugRow::OpenPinStrengthPicker => ("pick", false),
            LugRow::MeshSection => ("advanced", false),
            _ => ("cycle", false),
        },
        Some(UiAction::Editor(EditorAction::Vessel(act))) => match act {
            VesselAct::Row(VesselRow::Number(_)) => ("number", false),
            VesselAct::Row(VesselRow::OpenMaterialPicker) => ("pick", false),
            VesselAct::Edit(e) => (if e.is_text() { "text" } else { "number" }, false),
            _ => ("cycle", false),
        },
        Some(_) => ("cycle", false),
    }
}

/// The field behind `action` takes a number (not a tolerance or other text).
pub fn is_number(action: UiAction) -> bool {
    field_kind(&Some(action)).0 == "number"
}

/// The action that opens the typed prompt of the field behind `action` (the page's edit box replaces the window's prompt),
/// or `None` for an action that is not a field of a workbench page. A click on the Bushing bore, ID and friction rows
/// opens their picker; typing goes straight to the number.
pub fn typing(action: UiAction) -> Option<EditorAction> {
    match action {
        UiAction::Editor(EditorAction::Bushing(BushingAct::Row(FieldRow::Number(t)))) => Some(EditorAction::Bushing(BushingAct::TypeValue(t))),
        UiAction::Editor(a @ (EditorAction::Bushing(_) | EditorAction::Eccentric(_) | EditorAction::Preload(_) | EditorAction::Lug(_) | EditorAction::Vessel(_))) => Some(a),
        _ => None,
    }
}

fn dock_item(a: &mut Actions, item: &DockItem) -> Value {
    match item {
        DockItem::Bracket { lower, upper } => json!({"k": "bracket", "lower": lower, "upper": upper}),
        DockItem::Field { label, value, tone: t, action, focused } => {
            let (kind, pick) = field_kind(action);
            json!({"k": "field", "label": label, "value": value, "tone": tone(*t), "action": opt(action, |x| json!(a.id(*x))), "focused": focused, "kind": kind, "pick": pick})
        }
        DockItem::Verdict { headline, detail, tone: t, actions } => json!({"k": "verdict", "headline": headline, "detail": detail, "tone": tone(*t), "actions": entries(a, actions)}),
        DockItem::Figures(list) => json!({"k": "figures", "items": list.iter().map(|f| json!({"label": f.label, "value": f.value, "unit": f.unit, "detail": f.detail})).collect::<Vec<_>>()}),
        DockItem::Stat { label, value, note, note_tone, detail, action } => {
            json!({"k": "stat", "label": label, "value": value, "note": note, "noteTone": tone(*note_tone), "detail": detail, "action": opt(action, |x| json!(a.id(*x)))})
        }
        DockItem::Bars { rows, lo, hi } => {
            json!({"k": "bars", "lo": lo, "hi": hi, "rows": rows.iter().map(|r| json!({"label": r.label, "value": r.value, "text": r.text, "tone": tone(r.tone), "tag": r.tag, "action": opt(&r.action, |x| json!(a.id(*x)))})).collect::<Vec<_>>()})
        }
        DockItem::Plot(p) => {
            let mut v = plot(p);
            v["k"] = json!("plot");
            v
        }
        DockItem::Table(t) => table(a, t),
        DockItem::Run(d) => json!({"k": "run", "length": d.length, "supports": d.supports, "loads": d.loads, "curve": d.curve, "worst": d.worst, "curveLabel": d.curve_label, "note": d.note}),
        DockItem::Compare(c) => json!({
            "k": "compare", "heads": c.heads, "footer": c.footer,
            "rows": c.rows.iter().map(|r| json!({"title": r.title, "detail": r.detail, "values": r.values, "governing": r.governing, "bar": r.bar, "chip": r.chip.as_ref().map(|(t, k)| json!({"text": t, "tone": tone(*k)})), "dim": r.dim})).collect::<Vec<_>>(),
        }),
        other => shared_dock_item(a, other),
    }
}

fn card(a: &mut Actions, c: &Card) -> Value {
    json!({"id": c.id, "title": c.title, "tag": c.tag, "tagTone": tone(c.tag_tone), "folded": c.folded, "items": c.items.iter().map(|i| dock_item(a, i)).collect::<Vec<_>>()})
}

fn cards(a: &mut Actions, list: &[Card]) -> Value {
    Value::Array(list.iter().map(|c| card(a, c)).collect())
}

fn dialog(a: &mut Actions, d: &Dialog) -> Value {
    json!({
        "title": d.title, "intro": d.intro, "note": d.note,
        "rows": d.rows.iter().map(|(k, v)| json!({"label": k, "text": v})).collect::<Vec<_>>(),
        "options": d.options.iter().map(|o| json!({"label": o.label, "detail": o.detail, "on": o.on, "enabled": o.enabled, "action": opt(&o.action, |x| json!(a.id(*x)))})).collect::<Vec<_>>(),
        "cancel": entry(a, &d.cancel), "confirm": entry(a, &d.confirm),
    })
}

fn value_card(a: &mut Actions, c: &ValueCard) -> Value {
    let rows: Vec<Value> = c
        .rows
        .iter()
        .map(|r| match r {
            CardRow::Select { label, selected, options } => json!({"k": "select", "label": label, "selected": selected, "options": options.iter().map(|(t, x)| json!({"text": t, "action": a.id(*x)})).collect::<Vec<_>>()}),
            CardRow::Toggle { label, on, action } => json!({"k": "toggle", "label": label, "on": on, "action": a.id(*action)}),
            CardRow::Field { label, text, index, unit } => json!({"k": "field", "label": label, "text": text, "index": index, "unit": unit}),
            CardRow::Text(t) => json!({"k": "text", "text": t}),
            CardRow::Choice { label, detail, action, current } => json!({"k": "choice", "label": label, "detail": detail, "action": a.id(*action), "current": current}),
        })
        .collect();
    json!({"title": c.title, "tag": c.tag, "rows": rows, "applyLabel": c.apply_label, "apply": a.id(c.apply), "cancel": a.id(c.cancel)})
}

fn menus(a: &mut Actions, list: &[Menu]) -> Value {
    Value::Array(
        list.iter()
            .map(|m| {
                let items: Vec<Value> = m
                    .items
                    .iter()
                    .map(|i| match i {
                        Item::Entry(e) => entry(a, e),
                        Item::Separator => json!({"separator": true}),
                        Item::Heading(t) => json!({"heading": t}),
                    })
                    .collect();
                json!({"title": m.title, "items": items})
            })
            .collect(),
    )
}

/// Everything the page draws, as one snapshot. `status` and `title` are the session's; `fix` is its one-click fix.
pub struct Parts<'a> {
    pub workbench: &'a Workbench,
    pub menus: &'a [Menu],
    pub value_card: Option<&'a ValueCard>,
    pub status: String,
    pub title: String,
    pub fix: Option<(String, crate::gpu_viewer::controller::UiAction)>,
    /// The tooltip of an input row, by its label.
    pub hints: &'a [(String, String)],
    /// One-shot tab focus request (`tab`, monotonic `seq`).
    pub focus_tab: Option<(String, u64)>,
}

pub fn snapshot(p: &Parts, a: &mut Actions) -> Value {
    let w = p.workbench;
    json!({
        "title": p.title, "status": p.status,
        "fix": opt(&p.fix, |(label, act)| json!({"label": label, "action": a.id(*act)})),
        "chips": w.chips.iter().map(|(t, k)| json!({"text": t, "tone": tone(*k)})).collect::<Vec<_>>(),
        "actions": entries(a, &w.actions),
        "menus": menus(a, p.menus),
        "inputs": cards(a, &w.inputs), "inputsNote": w.inputs_note,
        "views": entries(a, &w.views), "fields": entries(a, &w.fields), "switches": entries(a, &w.switches),
        "show": match w.show {
            WorkbenchView::Split => json!("split"),
            WorkbenchView::Model => json!("model"),
            WorkbenchView::Sketch(i) => json!(format!("sketch{i}")),
        },
        "viewNote": w.view_note, "modelTitle": w.model_title, "modelHint": w.model_hint,
        "results": cards(a, &w.results), "under": cards(a, &w.under),
        "viewStatus": w.view_status.as_ref().map(|(t, k)| json!({"text": t, "tone": tone(*k)})),
        "dialog": w.dialog.as_ref().map(|d| dialog(a, d)),
        "valueCard": p.value_card.map(|c| value_card(a, c)),
        "hints": p.hints.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>(),
        "focusTab": p.focus_tab.as_ref().map(|(tab, seq)| json!({"tab": tab, "seq": seq})),
    })
}
