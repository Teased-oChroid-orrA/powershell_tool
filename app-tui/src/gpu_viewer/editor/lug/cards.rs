//! What the Lug Analysis workbench shows: the input cards, the result cards, the three panes of the HTML window and the
//! menus. Plain data built from the model and the last run. Row labels, values and hints are the model's
//! (`model::{row_label, display_value, field_hint}`, `LugUiModel::validation_hint`); every number comes from `lug-solver`
//! through `model::run` (`LugRun`: solution, checks, collapse, bushing, pin bending, comparison, notes).
use super::super::authoring::slug;
use super::{drawing, LugAct, LugSession};
use crate::gpu_viewer::{
    controller::UiAction,
    editor::{
        authoring::{Authoring, Card, Relevance},
        session::{EditorAction, Tone},
    },
    menu::{Entry, Item, Menu},
    ui::{Bar, DockItem, Look, Mark, Plot, Series, Workbench, WorkbenchView},
};
use crate::theme::fmt_margin;
use crate::toolboxes::lug_analysis::model::{self, Check, Comparison, FieldRow, LugRun, SolverChoice, Status};

fn act(a: LugAct) -> UiAction {
    UiAction::Editor(EditorAction::Lug(a))
}
fn entry(label: &str, shortcut: &str, a: LugAct) -> Entry {
    Entry::new(label, shortcut, act(a))
}
fn line(text: impl Into<String>, tone: Tone) -> DockItem {
    DockItem::text(text, tone)
}
fn value(label: impl Into<String>, text: impl Into<String>) -> DockItem {
    DockItem::field(label, text, Tone::Normal, None, false)
}
fn ksi(v: f64) -> String {
    format!("{:.1} ksi", v / 1000.0)
}
/// The window's tone for a check: a pass reads on, a warning or a failure warns.
fn tone(s: Status) -> Tone {
    match s {
        Status::Pass => Tone::On,
        Status::Warn | Status::Fail => Tone::Warn,
        Status::Info => Tone::Normal,
    }
}
fn ok_tone(ok: bool) -> Tone {
    if ok {
        Tone::On
    } else {
        Tone::Warn
    }
}
/// The relative difference of `a` from `b`, or a dash when `b` is zero.
fn diff(a: f64, b: f64) -> String {
    if b.abs() > 1e-12 {
        format!("{:+.1} %", 100.0 * (a / b - 1.0))
    } else {
        "-".into()
    }
}

/// The one-word answer over the checks (FAIL, REVIEW, PASS), what it rests on, the lowest margin as a phrase, and
/// whether every check is met.
struct Verdict {
    word: &'static str,
    because: String,
    lowest: String,
    pass: bool,
}
impl Verdict {
    /// The answer in one line (the status bar): "PASS: every check is met; lowest MS +0.12 (Ultimate)".
    fn line(&self) -> String {
        format!("{}: {}{}", self.word, self.because, self.lowest)
    }
    /// What goes under the headline: the reason and the lowest margin.
    fn detail(&self) -> String {
        format!("{}{}", self.because, self.lowest)
    }
}
fn verdict(checks: &[Check]) -> Verdict {
    let failing: Vec<&Check> = checks.iter().filter(|c| c.status == Status::Fail).collect();
    let warning = checks.iter().filter(|c| c.status == Status::Warn).count();
    let lowest = checks.iter().filter_map(|c| c.margin.map(|m| (m, c.name))).min_by(|a, b| a.0.total_cmp(&b.0));
    let (word, because) = if let Some(first) = failing.first() {
        ("FAIL", format!("{} check{} not met, first {}", failing.len(), if failing.len() == 1 { "" } else { "s" }, first.name))
    } else if warning > 0 {
        ("REVIEW", format!("{warning} check{} with a warning", if warning == 1 { "" } else { "s" }))
    } else {
        ("PASS", "every check is met".into())
    };
    let lowest = lowest.map_or(String::new(), |(m, name)| format!("; lowest MS {} ({name})", fmt_margin(m)));
    Verdict { word, because, lowest, pass: failing.is_empty() && warning == 0 }
}

impl LugSession {
    /// The analysis of the inputs shown is in and every check is met.
    pub(super) fn all_pass(&self) -> bool {
        self.current_run().is_some_and(|r| verdict(&r.checks).pass)
    }

    /// One line for the status bar: the verdict and lowest margin, or why there is none yet.
    pub(super) fn verdict(&self) -> String {
        if let Some(e) = self.error() {
            return format!("Cannot analyse: {e}.");
        }
        match self.current_run() {
            Some(run) => format!("{}.", verdict(&run.checks).line()),
            None if self.running() => "Analysing the lug...".into(),
            None => "Waiting for the analysis.".into(),
        }
    }

    // ------------------------------------------------------------------ inputs

    /// The window's text for an input row: the form's, with the mesh test's progress and the section's state.
    fn row_value(&self, row: FieldRow) -> String {
        match row {
            FieldRow::MeshAdvice => self.mesh_advice_text(),
            FieldRow::MeshSection => format!("{}, {}", if self.model.mesh_open { "Hide" } else { "Show" }, model::display_value(&self.model, row)),
            r => model::display_value(&self.model, r),
        }
    }

    /// The hover text of every input row on show: the model's own hint for it (what the value means, what Enter does).
    pub(super) fn input_hints(&self) -> Vec<(String, String)> {
        model::field_rows(&self.model).into_iter().filter(|r| !matches!(r, FieldRow::Header(_))).map(|r| (model::row_label(r).to_string(), model::field_hint(r).to_string())).filter(|(_, h)| !h.is_empty()).collect()
    }

    /// One card per section of the input rows (`field_rows`), in the form's own order; the Advanced settings row is the
    /// last row of the section before it and its sections follow it.
    pub(super) fn input_cards(&self) -> Vec<Card> {
        let mut sections: Vec<(String, Vec<DockItem>)> = Vec::new();
        for row in model::field_rows(&self.model) {
            if let FieldRow::Header(h) = row {
                sections.push((h.to_string(), Vec::new()));
                continue;
            }
            let mut items = vec![DockItem::field(model::row_label(row), self.row_value(row), Tone::Normal, Some(act(LugAct::Row(row))), false)];
            if let FieldRow::Number(t) = row {
                if let Some(why) = self.model.validation_hint(t) {
                    items.push(line(format!("{} {why}.", t.label()), Tone::Warn));
                }
            }
            match sections.last_mut() {
                Some(s) => s.1.extend(items),
                None => sections.push((String::new(), items)),
            }
        }
        sections
            .into_iter()
            .map(|(title, items)| {
                let title = if title.is_empty() { "Inputs".to_string() } else { title };
                Card::new(format!("lug-{}", slug(&title)), title, Relevance::Primary, items)
            })
            .collect()
    }

    // ------------------------------------------------------------------ results

    /// The verdict and every check, or why there is none yet.
    fn verdict_card(&self) -> Card {
        let mut items = Vec::new();
        if let Some(e) = self.error() {
            items.push(line(format!("Cannot analyse: {e}."), Tone::Warn));
        }
        let mut tag = "";
        match (&self.run, self.current_run().is_some()) {
            (None, _) if self.running() => items.push(line("Analysing the lug...", Tone::Dim)),
            (None, _) => items.push(line(if self.error().is_some() { "Every result needs inputs the solver accepts." } else { "Starts a moment after the inputs stop changing." }, Tone::Dim)),
            (Some(run), current) => {
                tag = if current { "current" } else { "stale" };
                if !current {
                    items.push(line(if self.running() { "Analysing the new inputs; the last completed analysis is shown." } else { "Showing the last completed analysis; the inputs have changed." }, Tone::Dim));
                }
                let v = verdict(&run.checks);
                items.insert(0, DockItem::Verdict { headline: v.word.into(), detail: v.detail(), tone: ok_tone(v.pass), actions: Vec::new() });
                // The margins on one scale (zero marked): a long bar is a comfortable one, so a margin past +2 is drawn as +2.
                let rows: Vec<Bar> = run
                    .checks
                    .iter()
                    .filter_map(|c| c.margin.filter(|m| m.is_finite()).map(|m| (c, m)))
                    .map(|(c, m)| Bar { label: c.name.into(), value: m, text: format!("MS {}", fmt_margin(m)), tone: tone(c.status), tag: String::new(), action: None })
                    .collect();
                if !rows.is_empty() {
                    let lo = rows.iter().map(|r| r.value).fold(-0.5_f64, f64::min);
                    items.push(DockItem::Bars { rows, lo, hi: 2.0 });
                }
                for c in &run.checks {
                    let ms = c.margin.map_or("-".to_string(), |m| format!("MS {}", fmt_margin(m)));
                    items.push(DockItem::Stat { label: c.name.into(), value: ms, note: match c.status { Status::Pass => "pass", Status::Warn => "warning", Status::Fail => "fail", Status::Info => "" }.into(), note_tone: tone(c.status), detail: c.detail.clone(), action: None });
                }
            }
        }
        Card::new("lug-verdict", "Result", Relevance::Primary, items).tag(tag)
    }

    /// The three panes of the HTML window: the inputs, the picture and the results.
    pub(super) fn workbench_data(&self) -> Workbench {
        let mut chips = vec![("in \u{b7} lbf \u{b7} psi".to_string(), Tone::Normal)];
        match (&self.run, self.current_run()) {
            (Some(run), Some(_)) => {
                let v = verdict(&run.checks);
                chips.push((v.word.to_string(), ok_tone(v.pass)));
            }
            (Some(run), None) => chips.push((format!("{} \u{b7} stale", verdict(&run.checks).word), Tone::Dim)),
            (None, _) => {}
        }
        if self.running() {
            chips.push(("analysing".to_string(), Tone::Dim));
        }
        let never = |what: &str| Err(format!("nothing to {what}"));
        let (picture, plots) = match &self.run {
            Some(run) => (self.picture_title(), run_plots(run)),
            None => (self.picture_title(), Vec::new()),
        };
        let (text, tone) = match (self.error(), self.current_run()) {
            (Some(e), _) => (format!("Cannot analyse: {e}."), Tone::Warn),
            (None, Some(run)) => {
                let v = verdict(&run.checks);
                (v.line(), ok_tone(v.pass))
            }
            (None, None) if self.running() => ("Analysing the lug...".to_string(), Tone::Dim),
            (None, None) => ("Waiting for the analysis.".to_string(), Tone::Dim),
        };
        Workbench {
            chips,
            actions: vec![
                entry("Undo", "Ctrl/Cmd+Z", LugAct::Undo).when(if self.undo.is_empty() { never("undo") } else { Ok(()) }),
                entry("Redo", "Ctrl/Cmd+Shift+Z", LugAct::Redo).when(if self.redo.is_empty() { never("redo") } else { Ok(()) }),
                entry("Save", "Ctrl/Cmd+S", LugAct::Save),
                self.export_entry(),
            ],
            inputs: self.input_cards(),
            inputs_note: "US customary inputs only (in, lbf, psi, deg F). The analysis follows every edit a moment after the inputs stop changing.".into(),
            views: Vec::new(),
            show: WorkbenchView::Model,
            fields: Vec::new(),
            switches: Vec::new(),
            view_note: "View only \u{b7} the inputs drive the picture".into(),
            model_title: picture,
            model_hint: "Drag to orbit \u{b7} wheel to zoom \u{b7} the lug is flat: the front view looks straight at it".into(),
            hero: None,
            sketches: Vec::new(),
            results: self.result_cards(),
            dialog: None,
            look: Look::BoxedTwoRow,
            under: plots,
            view_status: Some((text, tone)),
        }
    }

    /// The title over the picture: what it shows.
    fn picture_title(&self) -> String {
        if self.model.input().is_err() {
            "nothing to draw".into()
        } else if self.shows_result() {
            "FE mesh, contoured by the kernel's nodal field".into()
        } else if self.current_run().is_some() {
            "FE mesh by part (the legacy solver gives no nodal field)".into()
        } else if self.error().is_some() {
            "FE mesh by part (the analysis failed)".into()
        } else {
            "FE mesh by part while the analysis runs".into()
        }
    }

    /// Export report: enabled only while there is an analysis of the inputs shown.
    fn export_entry(&self) -> Entry {
        entry("Export report", "", LugAct::Export).when(if self.current_run().is_some() { Ok(()) } else { Err("the analysis of these inputs has not finished".into()) })
    }

    pub(super) fn result_cards(&self) -> Vec<Card> {
        let mut cards = vec![self.verdict_card()];
        if let Some(run) = &self.run {
            cards.extend(run_cards(run));
        }
        cards.push(self.drawing_card());
        cards
    }

    fn drawing_card(&self) -> Card {
        let text = if self.model.input().is_err() {
            return Card::new("lug-drawing", "Drawing", Relevance::Info, vec![line("Nothing to draw: the inputs make no lug.", Tone::Warn)]);
        } else if self.shows_result() {
            "The lug on its finite-element mesh, contoured by the kernel's nodal field (a half model is mirrored about the lug axis). Colour by chooses the field.".to_string()
        } else if self.current_run().is_some() {
            "The mesh coloured by part: the legacy solver gives no nodal field to contour.".to_string()
        } else if self.error().is_some() {
            "The mesh coloured by part: the analysis failed, so no stress to show.".to_string()
        } else {
            "The mesh coloured by part, the pin on the side the load drives it to, while the analysis runs; its stress follows.".to_string()
        };
        let mut items = vec![line(text, Tone::Dim)];
        if self.shows_result() {
            items.push(value("Fields", drawing::FIELDS.join(", ").to_lowercase()));
        }
        Card::new("lug-drawing", "Drawing", Relevance::Info, items)
    }

    // ------------------------------------------------------------------ menus

    pub(super) fn menu_bar(&self) -> Vec<Menu> {
        let never = |what: &str| Err(format!("nothing to {what}"));
        let item = |label: &str, a: LugAct| Item::Entry(entry(label, "", a));
        vec![
            Menu { title: "File".into(), items: vec![Item::Entry(entry("Save", "Ctrl/Cmd+S", LugAct::Save)), Item::Entry(self.export_entry())] },
            Menu {
                title: "Edit".into(),
                items: vec![
                    Item::Entry(entry("Undo", "Ctrl/Cmd+Z", LugAct::Undo).when(if self.undo.is_empty() { never("undo") } else { Ok(()) })),
                    Item::Entry(entry("Redo", "Ctrl/Cmd+Shift+Z", LugAct::Redo).when(if self.redo.is_empty() { never("redo") } else { Ok(()) })),
                ],
            },
            Menu {
                title: "Tools".into(),
                items: vec![
                    item("Lug material", LugAct::Row(FieldRow::OpenMaterialPicker)),
                    item("Head shape", LugAct::Row(FieldRow::ToggleHeadShape)),
                    item("Bushing", LugAct::Row(FieldRow::ToggleBushing)),
                    item("Solver", LugAct::Row(FieldRow::ToggleSolver)),
                    item("Plastic limit load", LugAct::Row(FieldRow::TogglePlastic)),
                    item("Mesh size test", LugAct::Row(FieldRow::MeshAdvice)),
                ],
            },
        ]
    }
}

/// Every result section, one card each, only those the run has.
fn run_cards(run: &LugRun) -> Vec<Card> {
    let (s, i) = (&run.solution, &run.input);
    let mut cards = Vec::new();

    let mut contact = vec![value("Load", format!("{:.1} lbf at {:.1} deg", i.case.load_lbf, i.case.angle_deg)), value("Pin travel", format!("{:.5} in", s.bearing_deflection))];
    if s.peak_pressure > 0.0 {
        let arc = if s.contact_arc_deg > 359.0 { "all round".to_string() } else { format!("{:.1} deg about {:.0} deg", s.contact_arc_deg, s.contact_centre_deg.rem_euclid(360.0)) };
        contact.push(value("Contact patch", arc));
        contact.push(value("Peak pressure", ksi(s.peak_pressure)));
        contact.push(value("Bearing P/(D t)", ksi(s.bearing_stress)));
        if i.pin.friction > 0.0 {
            let slipping = s.contact.iter().filter(|p| p.slipping).count();
            let touching = s.contact.iter().filter(|p| p.pressure > 0.0).count();
            contact.push(line(format!("Friction {:.2}: {slipping} of {touching} contact points slipping.", i.pin.friction), Tone::Dim));
        }
    } else {
        contact.push(line("The pin is not touching the bore (clearance).", Tone::Dim));
    }
    cards.push(Card::new("lug-contact", "Contact", Relevance::Primary, contact));

    cards.push(Card::new(
        "lug-stress",
        "Stress (elastic FE)",
        Relevance::Primary,
        vec![
            value("Peak hoop", format!("{} at {:.0} deg", ksi(s.peak_hoop), s.peak_hoop_angle_deg)),
            value("Peak von Mises", ksi(s.peak_von_mises)),
            value("Net section", ksi(s.net_section_stress)),
            value("Kt (net)", format!("{:.2}", s.kt_net)),
        ],
    ));

    if let Some(l) = &run.limit {
        let mut items = vec![
            value("Collapse load", format!("{:.0} lbf{}", l.limit_load_lbf, if l.plateau { "" } else { " (lower bound)" })),
            value("Flow stress", format!("{} ({})", ksi(l.flow_stress), i.flow_rule.label())),
        ];
        if i.case.load_lbf > 0.0 {
            let zone = l.curve.iter().max_by(|a, b| a.load_lbf.total_cmp(&b.load_lbf)).map_or(0.0, |c| c.plastic_fraction);
            items.push(value("Applied / collapse", format!("{:.0} %", 100.0 * i.case.load_lbf / l.limit_load_lbf)));
            items.push(value("Plastic zone", format!("{:.0} % of the lug at collapse", 100.0 * zone)));
        }
        cards.push(Card::new("lug-ultimate", "Ultimate (plastic collapse)", Relevance::Primary, items));
    }
    if let (Some(f), Some(e)) = (&run.finite, i.ductility) {
        let mut items = vec![value("Collapse load", format!("{:.0} lbf{}", f.collapse_lbf, if f.strain_limited || f.peak_reached { "" } else { " (lower bound)" })), value("Failure strain", format!("{e:.2}"))];
        if !(f.strain_limited || f.peak_reached) {
            items.push(line("The travel cap ended the run before the peak.", Tone::Dim));
        }
        if i.case.load_lbf > 0.0 {
            items.push(value("Applied / collapse", format!("{:.0} %", 100.0 * i.case.load_lbf / f.collapse_lbf)));
            items.push(value("Travel at collapse", format!("{:.4} in", f.curve.last().map_or(0.0, |c| c.travel))));
        }
        items.push(value("Run", format!("{} steps, {:.1} s", f.curve.len(), f.elapsed_ms / 1e3)));
        cards.push(Card::new("lug-finite", "Ultimate (finite strain)", Relevance::Primary, items));
    }
    if let (Some(b), Some(bi)) = (&s.bushing, &i.bushing) {
        cards.push(Card::new(
            "lug-bushing",
            "Bushing and fit",
            Relevance::Primary,
            vec![
                value("Fit pressure", format!("{} unloaded", ksi(b.fit_pressure_unloaded))),
                value("Fit", format!("{:+.4} in, friction {:.2}", bi.interference_dia, bi.friction)),
                value("Interface at load", format!("mean {}, peak {}", ksi(b.interface_mean_pressure), ksi(b.interface_peak_pressure))),
                value("Contact lost", format!("{:.0} % of the interface", 100.0 * b.separated_fraction)),
                value("Bushing hoop", format!("{} at {:.0} deg", ksi(b.peak_hoop), b.peak_hoop_angle_deg)),
                value("Bushing von Mises", ksi(b.peak_von_mises)),
                value("Bearing P/(ID t)", ksi(b.bearing_stress)),
            ],
        ));
    }
    if let Some((t, hoop)) = &run.thickness {
        cards.push(Card::new(
            "lug-pin-bending",
            "Pin bending",
            Relevance::Primary,
            vec![
                value("Peaking", format!("{:.2} x the mean over {} slices", t.peaking, t.slice_load.len())),
                value("Pin moment", format!("{:.0} lbf-in", t.max_moment)),
                value("Pin bending", ksi(t.pin_bending_stress)),
                value("Pin shear", ksi(t.pin_shear_stress)),
                value("Hoop, worst slice", ksi(*hoop)),
            ],
        ));
    }
    if let Some(c) = &run.comparison {
        cards.push(comparison_card(run, c));
    }
    if !run.notes.is_empty() {
        cards.push(Card::new("lug-notes", "Notes", Relevance::Primary, run.notes.iter().map(|n| line(n.clone(), Tone::Warn)).collect()));
    }
    cards.push(Card::new("lug-bore", "Bore profile (table)", Relevance::Context, bore_rows(run)).folded());
    if let Some(l) = &run.limit {
        let mut items = vec![line("Pin travel from its force-free position: load and plastic fraction.", Tone::Dim)];
        items.extend(l.curve.iter().map(|c| value(format!("{:.4} in", c.travel), format!("{:.0} lbf, {:.0} % plastic", c.load_lbf, 100.0 * c.plastic_fraction))));
        cards.push(Card::new("lug-collapse-curve", "Load-travel curve (table)", Relevance::Context, items).folded());
    }
    cards.push(model_card(run));
    cards
}

/// The legacy solver's numbers beside the kernel's, with the difference of each.
fn comparison_card(run: &LugRun, c: &Comparison) -> Card {
    let (k, l) = (&run.solution, &c.solution);
    let row = |name: &str, a: String, b: String, d: String| value(name, format!("{a} / {b} ({d})"));
    let mut items = vec![
        line("Kernel / legacy (difference):", Tone::Dim),
        row("Peak hoop", ksi(k.peak_hoop), ksi(l.peak_hoop), diff(k.peak_hoop, l.peak_hoop)),
        row("Peak von Mises", ksi(k.peak_von_mises), ksi(l.peak_von_mises), diff(k.peak_von_mises, l.peak_von_mises)),
        row("Peak pressure", ksi(k.peak_pressure), ksi(l.peak_pressure), diff(k.peak_pressure, l.peak_pressure)),
        row("Pin travel", format!("{:.5}", k.bearing_deflection), format!("{:.5} in", l.bearing_deflection), diff(k.bearing_deflection, l.bearing_deflection)),
        row("Contact patch", format!("{:.1}", k.contact_arc_deg), format!("{:.1} deg", l.contact_arc_deg), format!("{:+.1} deg", k.contact_arc_deg - l.contact_arc_deg)),
    ];
    if let (Some(a), Some(b)) = (&run.limit, &c.limit) {
        items.push(row("Collapse load", format!("{:.0}", a.limit_load_lbf), format!("{:.0} lbf", b.limit_load_lbf), diff(a.limit_load_lbf, b.limit_load_lbf)));
    }
    if let (Some(a), Some(b)) = (&run.finite, &c.finite) {
        items.push(row("Collapse (finite)", format!("{:.0}", a.collapse_lbf), format!("{:.0} lbf", b.collapse_lbf), diff(a.collapse_lbf, b.collapse_lbf)));
    }
    items.push(line(format!("Legacy solver {:.0} ms; kernel {:.0} ms.", c.ms, run.total_ms), Tone::Dim));
    Card::new("lug-comparison", "Solver comparison", Relevance::Primary, items)
}

/// One bore angle of the profile, ksi: contact pressure, friction (shear) and hoop stress on the pin-bearing surface, and
/// the bushing-to-lug fit pressure with a bushing.
struct BorePoint {
    angle: f64,
    pressure: f64,
    shear: f64,
    hoop: f64,
    fit: Option<f64>,
}

/// Bore angles every 15 degrees, read from the nearest bore and contact points; a half model's other side is its mirror
/// image.
fn bore_points(run: &LugRun) -> Vec<BorePoint> {
    let s = &run.solution;
    let symmetric = run.input.case.is_axial();
    let fold = |a: f64| {
        let a = a.rem_euclid(360.0);
        if symmetric && a > 180.0 {
            360.0 - a
        } else {
            a
        }
    };
    let apart = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    let mut points = Vec::new();
    for k in 0..24 {
        let ang = k as f64 * 15.0;
        let want = fold(ang);
        let bore = s.bore.iter().min_by(|a, b| apart(a.angle_deg, want).total_cmp(&apart(b.angle_deg, want)));
        let cp = s.contact.iter().min_by(|a, b| apart(a.angle_deg, want).total_cmp(&apart(b.angle_deg, want)));
        let (Some(bore), Some(cp)) = (bore, cp) else { continue };
        let shear = if symmetric && ang > 180.0 { -cp.shear } else { cp.shear };
        let fit = s.bushing.as_ref().map(|b| b.interface.iter().min_by(|x, y| apart(x.angle_deg, want).total_cmp(&apart(y.angle_deg, want))).map_or(0.0, |p| p.pressure) / 1000.0);
        points.push(BorePoint { angle: ang, pressure: cp.pressure / 1000.0, shear: shear / 1000.0, hoop: bore.hoop / 1000.0, fit });
    }
    points
}

/// The bore profile as table rows.
fn bore_rows(run: &LugRun) -> Vec<DockItem> {
    let mut items = vec![line(
        if run.solution.bushing.is_some() { "Pressure / friction / hoop on the pin-bearing surface (the bushing's bore), then the bushing-to-lug fit pressure, ksi." } else { "Pressure / friction / hoop stress on the bore surface, ksi; the angle is about the hole centre." },
        Tone::Dim,
    )];
    for p in bore_points(run) {
        let fit = p.fit.map_or(String::new(), |f| format!(", fit {f:.1}"));
        items.push(value(format!("{:.0} deg", p.angle), format!("{:.1} / {:.1} / {:.1}{fit}", p.pressure, p.shear, p.hoop)));
    }
    items
}

/// The two plots under the picture: the bore profile (every 15 degrees) and the load against the pin's travel to collapse.
fn run_plots(run: &LugRun) -> Vec<Card> {
    let mut cards = Vec::new();
    let points = bore_points(run);
    if !points.is_empty() {
        let series = |label: &str, color: u8, f: &dyn Fn(&BorePoint) -> Option<f64>| Series { label: label.into(), points: points.iter().filter_map(|p| f(p).map(|v| [p.angle, v])).collect(), color, dashed: false };
        let mut list = vec![series("contact pressure", 0, &|p| Some(p.pressure)), series("friction", 2, &|p| Some(p.shear)), series("hoop stress", 1, &|p| Some(p.hoop))];
        if points.iter().any(|p| p.fit.is_some()) {
            list.push(series("bushing fit pressure", 3, &|p| p.fit));
        }
        let peak = points.iter().max_by(|a, b| a.hoop.total_cmp(&b.hoop)).map(|p| Mark { at: [p.angle, p.hoop], text: format!("{:.1} ksi", p.hoop), color: 1 });
        let plot = Plot { x_label: "angle about the hole centre (deg)".into(), y_label: "ksi".into(), series: list, bands: Vec::new(), marks: peak.into_iter().collect() };
        cards.push(Card::new("lug-bore-plot", "Bore profile", Relevance::Context, vec![line("Pressure, friction and hoop stress on the bore surface every 15 degrees; a half model's other side is its mirror image.", Tone::Dim), DockItem::Plot(plot)]));
    }
    if let Some(l) = &run.limit {
        if l.curve.len() > 1 {
            let curve: Vec<[f64; 2]> = l.curve.iter().map(|c| [c.travel, c.load_lbf]).collect();
            let reach = curve.iter().map(|p| p[0]).fold(0.0, f64::max);
            let mut series = vec![Series { label: "load".into(), points: curve, color: 0, dashed: false }];
            if run.input.case.load_lbf > 0.0 {
                series.push(Series { label: "applied load".into(), points: vec![[0.0, run.input.case.load_lbf], [reach, run.input.case.load_lbf]], color: 1, dashed: true });
            }
            let peak = Mark { at: [l.curve.iter().max_by(|a, b| a.load_lbf.total_cmp(&b.load_lbf)).map_or(0.0, |c| c.travel), l.limit_load_lbf], text: format!("{:.0} lbf", l.limit_load_lbf), color: 0 };
            let plot = Plot { x_label: "pin travel (in)".into(), y_label: "load (lbf)".into(), series, bands: Vec::new(), marks: vec![peak] };
            cards.push(Card::new("lug-collapse-plot", "Load against pin travel", Relevance::Context, vec![line("The pin driven from its force-free position until the load peaks (plastic collapse).", Tone::Dim), DockItem::Plot(plot)]));
        }
    }
    cards
}

/// What was solved and how: the solver, the mesh, the iterations and the time.
fn model_card(run: &LugRun) -> Card {
    let s = &run.solution;
    let collapse = match (&run.limit, run.limit_reused) {
        (Some(_), true) => ", collapse reused",
        (Some(_), false) => ", collapse computed",
        _ => "",
    };
    Card::new(
        "lug-model",
        "Model",
        Relevance::Context,
        vec![
            value("Solver", if run.solver == SolverChoice::Kernel { "kernel (fea-core)" } else { "legacy condensed" }),
            value("Mesh", format!("{} nodes, {} dofs, {}", s.mesh.nodes, s.dofs, if run.input.case.is_axial() { "half lug" } else { "full lug" })),
            value("Aspect", format!("max {:.1}, bore {:.1}", s.mesh.aspect_max, s.mesh.bore_aspect_max)),
            value("Newton iterations", s.contact_iterations.to_string()),
            value("Time", format!("{:.0} ms ({}{collapse})", run.total_ms, if run.reused_model { "model reused" } else { "model built" })),
        ],
    )
}
