//! The multi-case inspector card (tabs Cases / Envelope / Probe / Section) and the value cards that edit a combination, the
//! probe and the cut plane. Everything prints in the problem's own unit system (`Problem::units`).
use super::multi::{sig, *};
use super::*;
use crate::{
    gpu_viewer::{
        controller::UiAction,
        editor::{
            authoring::{Card, Relevance},
            session::{EditorAction, Tone},
        },
        menu::Entry,
        page::Pill,
        ui::{CardRow, Compare, CompareRow, DockItem, Plot, Series},
    },
    toolboxes::fea_workbench::model::format_number as fmt,
};
use fea_problem::{
    case_set::{CaseSet, Data, EntryKind},
    margin::Strength,
    CaseCombination, Field,
};

fn ui(a: MultiAct) -> UiAction {
    UiAction::Editor(EditorAction::Solid(SolidAction::Multi(a)))
}
fn card_ui(a: SolidAction) -> UiAction {
    UiAction::Editor(EditorAction::Solid(a))
}

fn seg(label: &str, on: bool, a: MultiAct) -> Entry {
    Entry::new(label, "", ui(a)).checked(on)
}

fn number(text: &str, what: &str) -> Result<f64, String> {
    let v: f64 = text.trim().parse().map_err(|_| format!("{what}: '{}' is not a number", text.trim()))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("{what} must be finite"))
    }
}

/// A combination factor: one number (`1.4`) or a range `lo..hi` (`0..1.7`, lower end below the upper end).
pub(super) fn factor_range(text: &str, what: &str) -> Result<(f64, f64), String> {
    match text.split_once("..") {
        None => number(text, what).map(|f| (f, f)),
        Some((lo, hi)) => {
            let (lo, hi) = (number(lo, what)?, number(hi, what)?);
            if lo < hi {
                Ok((lo, hi))
            } else {
                Err(format!("{what}: the range '{}' needs its lower end below its upper end", text.trim()))
            }
        }
    }
}

/// The text of a combination factor: `1.4`, or `0..1.7` for a range.
fn factor_text(c: &CaseCombination, case: usize) -> String {
    if c.upper.iter().any(|(k, _)| *k == case) {
        format!("{}..{}", fmt(c.factor(case)), fmt(c.upper_factor(case)))
    } else {
        fmt(c.factor(case))
    }
}

impl SolidSession {
    /// The multi-case card: shown when the model has load cases (or results of them).
    pub(super) fn multi_cards(&self) -> Vec<Card> {
        if !self.problem.study.is_structural() && self.problem.cases.len() >= 2 {
            // Said, not silently ignored: a steady heat study has no stresses to keep per case.
            let note = DockItem::text(format!("This is a {} study: load cases, combinations, envelopes and margins of safety apply to the stresses of a structural or thermal-stress study, so they are not worked out here.", self.problem.study.label()), Tone::Warn);
            let mut card = Card::new("multicase", "Load cases", Relevance::Info, vec![note]);
            card.steps = vec!["Simulation"];
            return vec![card];
        }
        if !self.problem.study.is_structural() || (self.problem.cases.len() < 2 && self.mc.set.is_none()) {
            return Vec::new();
        }
        let m = &self.mc;
        let mut items = vec![DockItem::Segmented(vec![
            seg("Cases", m.tab == MultiTab::Cases, MultiAct::Tab(MultiTab::Cases)),
            seg("Envelope", m.tab == MultiTab::Envelope, MultiAct::Tab(MultiTab::Envelope)),
            seg("Probe", m.tab == MultiTab::Probe, MultiAct::Tab(MultiTab::Probe)),
            seg("Section", m.tab == MultiTab::Section, MultiAct::Tab(MultiTab::Section)),
        ])];
        // What the tabs show: the results, when they belong to the model as it is.
        let set = self.multi_current().cloned();
        items.extend(self.multi_status_items(set.as_deref()));
        if let Some(set) = &set {
            match m.tab {
                MultiTab::Cases => items.extend(self.cases_tab(set)),
                MultiTab::Envelope => items.extend(self.envelope_tab(set)),
                MultiTab::Probe => items.extend(self.probe_tab(set)),
                MultiTab::Section => items.extend(self.section_tab(set)),
            }
        } else if m.tab == MultiTab::Cases {
            items.extend(self.combinations_items());
        }
        let mut card = Card::new("multicase", "Load cases", Relevance::Info, items);
        card.steps = vec!["Simulation"];
        vec![card]
    }

    fn multi_status_items(&self, set: Option<&CaseSet>) -> Vec<DockItem> {
        let m = &self.mc;
        let mut out = Vec::new();
        let available = self.multi_availability();
        let solve = Pill::new(if m.worker.is_running() { "Solving..." } else { "Solve all cases" }, if available.is_ok() { Tone::On } else { Tone::Dim }, available.clone().ok().map(|_| ui(MultiAct::SolveAll)), false);
        let mut pills = vec![solve];
        if set.is_some_and(|s| s.mesh().is_some()) {
            pills.push(Pill::new("Export results", Tone::Normal, Some(ui(MultiAct::Export)), false));
        }
        if self.current_solution().is_some() && m.show {
            pills.push(Pill::new("Show single result", Tone::Normal, Some(ui(MultiAct::ShowSingle)), false));
        }
        out.push(DockItem::Pills(pills));
        if let Err(why) = available {
            if self.problem.cases.len() >= 2 {
                out.push(DockItem::text(why, Tone::Dim));
            }
        }
        match (set, &m.set) {
            (Some(s), _) => {
                let ok = s.entries.iter().filter(|e| e.data.is_ok()).count();
                out.push(DockItem::text(format!("{ok} of {} results solved. Stress in {}, displacement in {}.", s.entries.len(), self.problem.units.stress(), self.problem.units.length()), if ok == s.entries.len() { Tone::On } else { Tone::Warn }));
                out.extend(s.notes.iter().map(|n| DockItem::text(n.clone(), Tone::Dim)));
            }
            (None, Some(_)) => out.push(DockItem::text("The model changed since these were solved: Solve all cases again.", Tone::Warn)),
            (None, None) => out.push(DockItem::text("Solve all cases to keep one result for each, then combine, compare, envelope, probe and cut them.", Tone::Dim)),
        }
        out
    }

    // ------------------------------------------------------------------ tabs

    fn cases_tab(&self, set: &CaseSet) -> Vec<DockItem> {
        let m = &self.mc;
        let mut out = vec![DockItem::Segmented(vec![
            seg("Case", m.kind == SourceKind::Case, MultiAct::Source(SourceKind::Case)),
            seg("Combination", m.kind == SourceKind::Combination, MultiAct::Source(SourceKind::Combination)),
            seg("Envelope", m.kind == SourceKind::Envelope, MultiAct::Source(SourceKind::Envelope)),
            seg("A \u{2212} B", m.kind == SourceKind::Diff, MultiAct::Source(SourceKind::Diff)),
        ])];
        let vm = set.extremes_table(Field::VonMises);
        let disp = set.extremes_table(Field::Displacement);
        let peak = vm.iter().filter_map(|r| r.extremes.as_ref().ok().map(|e| (r.entry, e.max))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
        let mut table = Compare { heads: vec!["Result".into(), "Max vM".into(), "Max |u|".into()], rows: Vec::new(), footer: "The highlighted row governs the von Mises stress.".into() };
        for (row, d) in vm.iter().zip(&disp) {
            let entry = &set.entries[row.entry];
            let shown = matches!(m.kind, SourceKind::Case | SourceKind::Combination) && m.entry == row.entry;
            table.rows.push(match (&row.extremes, &d.extremes) {
                (Ok(v), Ok(u)) => CompareRow {
                    title: format!("{}{}", entry.name, if shown { " (shown)" } else { "" }),
                    detail: String::new(),
                    values: vec![sig(v.max), sig(u.max)],
                    governing: peak == Some(row.entry),
                    chip: match entry.data.as_ref().map(Data::method) {
                        _ if set.combination_entry(row.entry).is_some_and(|c| c.ranged) => Some(("range end".to_string(), Tone::Warn)),
                        Ok(fea_problem::case_set::Method::Superposed) => Some(("superposed".to_string(), Tone::On)),
                        Ok(_) if matches!(entry.kind, EntryKind::Combination(_)) => Some(("solved".to_string(), Tone::Warn)),
                        _ => None,
                    },
                    ..Default::default()
                },
                (Err(why), _) | (_, Err(why)) => CompareRow { title: entry.name.clone(), detail: format!("not solved: {why}"), values: vec!["-".into(), "-".into()], dim: true, chip: Some(("failed".into(), Tone::Warn)), ..Default::default() },
            });
        }
        out.push(DockItem::Compare(Box::new(table)));
        let pills = |pick: &dyn Fn(usize) -> MultiAct, on: &dyn Fn(usize) -> bool| -> DockItem {
            DockItem::Pills(set.entries.iter().enumerate().filter(|(_, e)| e.data.is_ok()).map(|(i, e)| Pill::new(e.name.clone(), Tone::Normal, Some(ui(pick(i))), on(i))).collect())
        };
        match m.kind {
            SourceKind::Case | SourceKind::Combination => {
                out.push(DockItem::text("Show", Tone::Dim));
                out.push(pills(&MultiAct::Show, &|i| m.entry == i));
            }
            SourceKind::Diff => {
                out.push(DockItem::text("A", Tone::Dim));
                out.push(pills(&MultiAct::DiffA, &|i| m.diff.0 == i));
                out.push(DockItem::text("B", Tone::Dim));
                out.push(pills(&MultiAct::DiffB, &|i| m.diff.1 == i));
                out.push(DockItem::text("The model is coloured by the difference field A \u{2212} B, node by node.", Tone::Dim));
            }
            SourceKind::Envelope | SourceKind::Margin => out.push(DockItem::text("See the Envelope tab.", Tone::Dim)),
        }
        out.extend(self.combinations_items());
        out
    }

    /// The combinations: one row each (click edits) with the way it is worked out, and the one that adds a new one.
    fn combinations_items(&self) -> Vec<DockItem> {
        let mut out = vec![DockItem::Heading("Combinations".into())];
        for (j, c) in self.problem.combinations.iter().enumerate() {
            let terms: Vec<String> = c.terms.iter().map(|(k, _)| format!("{} {}", factor_text(c, *k), self.problem.cases.get(*k).map_or("?", |c| c.name.as_str()))).collect();
            out.push(DockItem::row(format!("\u{03A3} {}: {}", c.name, terms.join(" + ")), Tone::Normal, Some(card_ui(SolidAction::OpenCard(CardForm::Combination(j)))), false));
            let mut how = match self.problem.combination_refusal(&c.terms) {
                None => "superposed: the case results are added (linear static)".to_string(),
                Some(why) => format!("solved as a load case of its own, not added: {why}"),
            };
            if c.is_ranged() {
                how = match c.patterns() {
                    Ok(p) => format!("range: {} end patterns, each {}", p.len(), how.split(": ").next().unwrap_or("worked out")),
                    Err(why) => why,
                };
            }
            out.push(DockItem::Pills(vec![Pill::new("Remove", Tone::Dim, Some(ui(MultiAct::RemoveCombination(j))), false)]));
            out.push(DockItem::text(how, Tone::Dim));
        }
        out.push(DockItem::row("New combination...", Tone::On, Some(ui(MultiAct::NewCombination)), false));
        out
    }

    fn envelope_tab(&self, set: &CaseSet) -> Vec<DockItem> {
        let m = &self.mc;
        let on = |v: EnvView| m.kind == SourceKind::Envelope && m.env == v;
        let mut out = vec![
            DockItem::text(format!("Over all {} solved results (von Mises)", set.entries.iter().filter(|e| e.data.is_ok()).count()), Tone::Dim),
            DockItem::Segmented(vec![seg("Max", on(EnvView::Max), MultiAct::EnvView(EnvView::Max)), seg("Min", on(EnvView::Min), MultiAct::EnvView(EnvView::Min)), seg("Governing case", on(EnvView::Governing), MultiAct::EnvView(EnvView::Governing))]),
            DockItem::Segmented(vec![seg("Per node", !m.env_element, MultiAct::EnvElement(false)), seg("Per element", m.env_element, MultiAct::EnvElement(true))]),
            DockItem::text("Max and min colour the model by the envelope; Governing case by the result that gives each node's maximum. An element's value is the mean of its nodes.", Tone::Dim),
        ];
        match set.envelope(Field::VonMises, &[]) {
            Ok(env) => {
                let n = env.node_max.len().max(1) as f64;
                let mut share = vec![0usize; set.entries.len()];
                for e in &env.node_max_entry {
                    share[*e] += 1;
                }
                let top = share.iter().copied().max().unwrap_or(0).max(1);
                let mut table = Compare { heads: vec!["Result".into(), "Governs".into()], rows: Vec::new(), footer: String::new() };
                for (i, e) in set.entries.iter().enumerate().filter(|(i, _)| env.entries.contains(i)) {
                    let chip = set.combination_entry(i).is_some_and(|c| c.ranged).then(|| ("range end".to_string(), Tone::Warn));
                    table.rows.push(CompareRow { title: e.name.clone(), values: vec![format!("{:.0} %", 100.0 * share[i] as f64 / n)], governing: share[i] == top, bar: Some(share[i] as f32 / top as f32), chip, ..Default::default() });
                }
                if self.problem.combinations.iter().any(CaseCombination::is_ranged) {
                    out.push(DockItem::text("A ranged combination counts as its end patterns. The maximum covers every loading inside the ranges (none exceeds it). The minimum is exact for signed fields (stress components, displacements); for von Mises it is the smallest end value, and the true minimum can lie between the ends.", Tone::Dim));
                }
                table.footer = "Share of the nodes whose maximum von Mises comes from that result.".into();
                out.push(DockItem::Compare(Box::new(table)));
                if let Some((k, v)) = env.node_max.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) {
                    let at = set.mesh().map(|mesh| mesh.nodes[k]).unwrap_or_default();
                    out.push(DockItem::text(format!("Peak of the envelope: {} {} at ({}, {}, {}) from '{}'.", sig(*v), self.problem.units.stress(), fmt(at[0]), fmt(at[1]), fmt(at[2]), set.entries[env.node_max_entry[k]].name), Tone::Normal));
                }
            }
            Err(why) => out.push(DockItem::text(why, Tone::Warn)),
        }
        out.extend(self.margin_items(set));
        out
    }

    /// The margin of safety of the chosen strength over all results: the smallest of each result, the one that governs, and a
    /// button that colours the model by it.
    fn margin_items(&self, set: &CaseSet) -> Vec<DockItem> {
        let m = &self.mc;
        let strength_seg = |s: Strength, label: &str| seg(label, m.strength == s, MultiAct::Margin(s));
        let mut out = vec![
            DockItem::Heading("Margin of safety".into()),
            DockItem::Segmented(vec![strength_seg(Strength::Yield, "Yield"), strength_seg(Strength::Ultimate, "Ftu"), strength_seg(Strength::ShearUltimate, "Fsu")]),
            DockItem::text(format!("MS = allowable / {} - 1, from the material's own {}; no factor of safety is applied.", m.strength.demand_name(), match m.strength {
                Strength::Yield => "yield stress",
                Strength::Ultimate => "Ftu",
                _ => "Fsu",
            }), Tone::Dim),
        ];
        match set.margins(m.strength, &[]) {
            Ok(margins) => {
                let ms = |v: f64| if v.is_finite() { format!("{:+.2}", v) } else { "no load".to_string() };
                let worst = margins.governing.map(|g| g.entry);
                let mut table = Compare { heads: vec!["Result".into(), "Min MS".into()], rows: Vec::new(), footer: String::new() };
                for r in &margins.rows {
                    let value = r.min.map_or(f64::INFINITY, |x| x.margin);
                    table.rows.push(CompareRow { title: r.name.clone(), values: vec![ms(value)], governing: worst == Some(r.entry), dim: r.min.is_none(), ..Default::default() });
                }
                table.footer = "The highlighted row has the lowest margin; a negative margin is a node past the allowable.".into();
                out.push(DockItem::Compare(Box::new(table)));
                match margins.governing {
                    Some(g) => {
                        let at = g.at;
                        out.push(DockItem::text(
                            format!("Lowest margin {} at ({}, {}, {}) from '{}': {} {} against {} {}.", ms(g.margin), fmt(at[0]), fmt(at[1]), fmt(at[2]), set.entries[g.entry].name, sig(g.demand), self.problem.units.stress(), sig(g.allowable), self.problem.units.stress()),
                            if g.margin < 0.0 { Tone::Warn } else { Tone::Normal },
                        ));
                        if margins.failing_nodes() > 0 {
                            out.push(DockItem::text(format!("{} of {} nodes have a negative margin.", margins.failing_nodes(), margins.node_margin.len()), Tone::Warn));
                        }
                    }
                    None => out.push(DockItem::text("No result loads the model: there is no margin to report.", Tone::Dim)),
                }
                out.push(DockItem::Pills(vec![Pill::new("Colour the model by it", Tone::On, Some(ui(MultiAct::Margin(m.strength))), m.kind == SourceKind::Margin)]));
            }
            Err(why) => out.push(DockItem::text(why, Tone::Warn)),
        }
        out.push(DockItem::text("Bearing (Fbru) is not a stress field: it needs the bearing stress at a fastener or pin, which the Bushing and Plate Edge workbenches work out. Load cases cover static stress results: natural-frequency (modal) and heat-only studies do not use them.", Tone::Dim));
        out
    }

    fn probe_tab(&self, set: &CaseSet) -> Vec<DockItem> {
        let m = &self.mc;
        let mut out = vec![DockItem::Segmented(vec![
            seg("Node", m.probe_kind == ProbeKind::Node, MultiAct::ProbeKind(ProbeKind::Node)),
            seg("Element", m.probe_kind == ProbeKind::Element, MultiAct::ProbeKind(ProbeKind::Element)),
            seg("Point", m.probe_kind == ProbeKind::Point, MultiAct::ProbeKind(ProbeKind::Point)),
        ])];
        let place = match m.probe {
            Some(ProbeAt::Node(i)) => format!("node {}", i + 1),
            Some(ProbeAt::Element(i)) => format!("element {}", i + 1),
            Some(ProbeAt::Point(p)) => format!("({}, {}, {})", fmt(p[0]), fmt(p[1]), fmt(p[2])),
            None => "not placed".into(),
        };
        out.push(DockItem::field("Probe P1", place, Tone::Normal, Some(card_ui(SolidAction::OpenCard(CardForm::Probe))), false));
        out.push(DockItem::Pills(vec![Pill::new(if m.pick_armed { "Click the model..." } else { "Pick on model" }, Tone::On, Some(ui(MultiAct::ProbePick)), m.pick_armed)]));
        out.push(DockItem::text("A point is read with the element's shape functions (a node reads that node's value); outside the model there is no value.", Tone::Dim));
        match self.multi_probe() {
            Some(probe) => {
                let fields = [Field::VonMises, Field::MaxPrincipal, Field::Displacement];
                let rows = set.probe_table(&probe, &fields);
                let mut table = Compare { heads: vec!["Result".into(), "vM".into(), "\u{03C3}1".into(), "|u|".into()], rows: Vec::new(), footer: format!("Stress in {}, displacement in {}.", self.problem.units.stress(), self.problem.units.length()) };
                let top = rows.iter().filter_map(|r| r.values.as_ref().ok().map(|v| (r.entry, v[0]))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
                for r in &rows {
                    table.rows.push(match &r.values {
                        Ok(v) => CompareRow { title: r.name.clone(), values: v.iter().map(|x| sig(*x)).collect(), governing: top == Some(r.entry), ..Default::default() },
                        Err(why) => CompareRow { title: r.name.clone(), detail: why.clone(), values: vec!["-".into(); 3], dim: true, ..Default::default() },
                    });
                }
                out.push(DockItem::Compare(Box::new(table)));
            }
            None if m.probe.is_some() => out.push(DockItem::text("No element contains that point.", Tone::Warn)),
            None => {}
        }
        out
    }

    fn section_tab(&self, set: &CaseSet) -> Vec<DockItem> {
        let m = &self.mc;
        let solid = self.problem.analysis_dim() == 3;
        let len = self.problem.units.length();
        let open = Some(card_ui(SolidAction::OpenCard(CardForm::Section)));
        let ends = |l: [f64; 4]| format!("({}, {}) to ({}, {})", fmt(l[0]), fmt(l[1]), fmt(l[2]), fmt(l[3]));
        let mut out = Vec::new();
        if solid {
            out.push(DockItem::Segmented(vec![
                seg("x", m.section.axis == SectionAxis::X, MultiAct::SectionAxis(SectionAxis::X)),
                seg("y", m.section.axis == SectionAxis::Y, MultiAct::SectionAxis(SectionAxis::Y)),
                seg("z", m.section.axis == SectionAxis::Z, MultiAct::SectionAxis(SectionAxis::Z)),
                seg("Custom", m.section.axis == SectionAxis::Custom, MultiAct::SectionAxis(SectionAxis::Custom)),
            ]));
            let Some(plane) = self.section_plane() else { return out };
            out.push(DockItem::field("Position", format!("{} {len}", fmt(plane.normal.iter().zip(plane.origin).map(|(n, o)| n * o).sum::<f64>())), Tone::Normal, open, false));
            out.push(DockItem::field("Normal", format!("{}, {}, {}", fmt(plane.normal[0]), fmt(plane.normal[1]), fmt(plane.normal[2])), Tone::Normal, open, false));
            out.push(DockItem::text("The side of the model in front of the plane is cut away and the cut face carries the shown result.", Tone::Dim));
        } else {
            out.push(DockItem::text("A plane model has no cut face: read it along a line.", Tone::Dim));
        }
        let Some((a, b, line)) = self.profile_line() else { return out };
        out.push(DockItem::field(if solid { "Line in the plane" } else { "Line" }, ends(line), Tone::Normal, open, false));
        let plotted: Vec<usize> = if m.plotted.is_empty() { vec![m.entry.min(set.entries.len().saturating_sub(1))] } else { m.plotted.iter().copied().collect() };
        let series: Vec<Series> = plotted
            .iter()
            .enumerate()
            .filter(|(_, e)| set.entries.get(**e).is_some_and(|x| x.data.is_ok()))
            .flat_map(|(k, &e)| {
                let runs = self.multi_profile(e, Field::VonMises, a, b, PROFILE_SAMPLES);
                runs.into_iter().map(move |points| Series { label: set.entries[e].name.clone(), points, color: (k % 5) as u8, dashed: k % 2 == 1 })
            })
            .collect();
        out.push(DockItem::Plot(Plot { x_label: format!("distance along the line [{len}]"), y_label: format!("von Mises [{}]", self.problem.units.stress()), series, ..Plot::default() }));
        out.push(DockItem::Chips { label: "Plot".into(), chips: set.entries.iter().enumerate().filter(|(_, e)| e.data.is_ok()).map(|(i, e)| Entry::new(e.name.clone(), "", ui(MultiAct::PlotEntry(i))).checked(plotted.contains(&i))).collect() });
        out
    }

    // ------------------------------------------------------------------ value cards

    /// Initial toggles and field texts of the cards of this file; `None` for the other forms.
    pub(super) fn multi_card_open(&mut self, form: CardForm) -> Option<(Vec<bool>, Vec<String>)> {
        match form {
            CardForm::Combination(j) => {
                let cases = self.problem.cases.len();
                let (name, factors) = match self.problem.combinations.get(j) {
                    Some(c) => (c.name.clone(), (0..cases).map(|k| factor_text(c, k)).collect::<Vec<_>>()),
                    None => (format!("Combination {}", self.problem.combinations.len() + 1), (0..cases).map(|k| if k == 0 { "1".to_string() } else { "0".to_string() }).collect()),
                };
                if cases < 2 {
                    self.status = "A combination needs at least two load cases.".into();
                    return Some((Vec::new(), Vec::new()));
                }
                Some((Vec::new(), std::iter::once(name).chain(factors).collect()))
            }
            CardForm::Probe => {
                let p = match self.mc.probe {
                    Some(ProbeAt::Point(p)) => p,
                    Some(ProbeAt::Node(i)) => self.mc.set.as_ref().and_then(|s| s.mesh()).and_then(|m| m.nodes.get(i)).copied().unwrap_or_default(),
                    _ => [0.0; 3],
                };
                Some((
                    Vec::new(),
                    match self.mc.probe_kind {
                        ProbeKind::Node => vec![format!("{}", if let Some(ProbeAt::Node(i)) = self.mc.probe { i + 1 } else { 1 })],
                        ProbeKind::Element => vec![format!("{}", if let Some(ProbeAt::Element(i)) = self.mc.probe { i + 1 } else { 1 })],
                        ProbeKind::Point => p.iter().map(|v| fmt(*v)).collect(),
                    },
                ))
            }
            CardForm::Section => {
                let plane = self.section_plane();
                let (pos, normal) = match &plane {
                    Some(p) => (p.normal.iter().zip(p.origin).map(|(n, o)| n * o).sum::<f64>(), p.normal),
                    None => (0.0, [1.0, 0.0, 0.0]),
                };
                let line = self.profile_line().map(|l| l.2).or(self.mc.section.line).unwrap_or([0.0; 4]);
                Some((Vec::new(), [pos, normal[0], normal[1], normal[2], line[0], line[1], line[2], line[3]].iter().map(|v| fmt(*v)).collect()))
            }
            _ => None,
        }
    }

    pub(super) fn multi_card_rows(&self, c: &cards::CardState) -> Option<(String, String, f32, Vec<CardRow>, String)> {
        let field = |label: &str, index: usize, unit: &str| CardRow::Field { label: label.to_string(), text: c.fields.get(index).cloned().unwrap_or_default(), index, unit: unit.to_string() };
        let len = self.problem.units.length();
        match c.form {
            CardForm::Combination(j) => {
                let mut rows = vec![field("Name", 0, "")];
                for (k, case) in self.problem.cases.iter().enumerate() {
                    rows.push(field(&case.name, k + 1, "factor"));
                }
                rows.push(CardRow::Text("The result is the sum of each case's result times its factor (0 leaves a case out). Linear static problems add the results; contact, plasticity and thermal studies solve the combined loads instead.".into()));
                rows.push(CardRow::Text(format!("A factor may be a range, 0..1.7: it then takes any value between its ends, independently of the others, and the envelope is taken over all of them. Each ranged factor doubles the results (at most {} ranged factors): one for every end of every range.", fea_problem::cases::MAX_RANGED)));
                Some((if j == usize::MAX { "New combination".into() } else { "Combination".into() }, "factored sum of cases".into(), 330.0, rows, "Apply".into()))
            }
            CardForm::Probe => {
                let rows = match self.mc.probe_kind {
                    ProbeKind::Node => vec![field("Node number", 0, ""), CardRow::Text("Numbered from 1 in the mesh.".into())],
                    ProbeKind::Element => vec![field("Element number", 0, ""), CardRow::Text("Numbered from 1, blocks in order; the element's mean value is read.".into())],
                    ProbeKind::Point => {
                        let mut r = vec![field("x", 0, len), field("y", 1, len)];
                        if self.problem.analysis_dim() == 3 {
                            r.push(field("z", 2, len));
                        }
                        r.push(CardRow::Text("Read with the element's shape functions where the point lies.".into()));
                        r
                    }
                };
                Some(("Probe P1".into(), "result probe".into(), 270.0, rows, "Apply".into()))
            }
            CardForm::Section => {
                let solid = self.problem.analysis_dim() == 3;
                let mut rows = Vec::new();
                if solid {
                    rows.push(field("Position", 0, len));
                    if self.mc.section.axis == SectionAxis::Custom {
                        rows.extend([field("Normal x", 1, ""), field("Normal y", 2, ""), field("Normal z", 3, "")]);
                    }
                    rows.extend([field("Line from u", 4, len), field("Line from v", 5, len), field("Line to u", 6, len), field("Line to v", 7, len)]);
                    rows.push(CardRow::Text("Position is the plane's coordinate along its normal; u and v run along the plane's axes (x plane: y, z; y plane: z, x; z plane: x, y).".into()));
                } else {
                    rows.extend([field("From x", 4, len), field("From y", 5, len), field("To x", 6, len), field("To y", 7, len)]);
                }
                Some(("Section cut".into(), "plane and line".into(), 290.0, rows, "Apply".into()))
            }
            _ => None,
        }
    }

    /// Write one of this file's cards. Returns whether the card should close.
    pub(super) fn multi_card_apply(&mut self, c: &cards::CardState) -> Option<bool> {
        match c.form {
            CardForm::Combination(j) => {
                let name = c.fields.first()?.trim().to_string();
                if name.is_empty() {
                    self.status = "Give the combination a name.".into();
                    return Some(false);
                }
                let mut combo = CaseCombination::new(&name);
                for (k, t) in c.fields.iter().skip(1).enumerate() {
                    match factor_range(t, &format!("Factor of case {}", k + 1)) {
                        Ok((lo, hi)) => combo.set_range(k, lo, hi),
                        Err(e) => {
                            self.status = e;
                            return Some(false);
                        }
                    }
                }
                if combo.terms.is_empty() {
                    self.status = "Give at least one case a factor other than 0.".into();
                    return Some(false);
                }
                if let Err(e) = combo.patterns() {
                    self.status = e;
                    return Some(false);
                }
                self.edit(|p| match p.combinations.get_mut(j) {
                    Some(slot) => *slot = combo.clone(),
                    None => p.combinations.push(combo.clone()),
                });
                self.status = format!("Combination '{name}' saved.");
                Some(true)
            }
            CardForm::Probe => {
                let n = match self.mc.set.as_ref().and_then(|s| s.mesh()) {
                    Some(mesh) => (mesh.nodes.len(), mesh.n_elems()),
                    None => (0, 0),
                };
                let parsed: Result<Vec<f64>, String> = c.fields.iter().enumerate().map(|(i, t)| number(t, ["First value", "Second value", "Third value"][i.min(2)])).collect();
                let values = match parsed {
                    Ok(v) => v,
                    Err(e) => {
                        self.status = e;
                        return Some(false);
                    }
                };
                let index = |what: &str, count: usize| -> Result<usize, String> {
                    let k = values.first().copied().unwrap_or(0.0);
                    if k.fract() != 0.0 || k < 1.0 || k as usize > count {
                        Err(format!("{what} number: 1 to {count}"))
                    } else {
                        Ok(k as usize - 1)
                    }
                };
                let at = match self.mc.probe_kind {
                    ProbeKind::Node => index("Node", n.0).map(ProbeAt::Node),
                    ProbeKind::Element => index("Element", n.1).map(ProbeAt::Element),
                    ProbeKind::Point => Ok(ProbeAt::Point([values[0], values.get(1).copied().unwrap_or(0.0), values.get(2).copied().unwrap_or(0.0)])),
                };
                match at {
                    Ok(a) => {
                        self.mc.set_probe(Some(a));
                        self.dirty = true;
                        Some(true)
                    }
                    Err(e) => {
                        self.status = e;
                        Some(false)
                    }
                }
            }
            CardForm::Section => {
                let parsed: Result<Vec<f64>, String> = c.fields.iter().enumerate().map(|(i, t)| number(t, ["Position", "Normal x", "Normal y", "Normal z", "Line from u", "Line from v", "Line to u", "Line to v"][i.min(7)])).collect();
                let v = match parsed {
                    Ok(v) if v.len() == 8 => v,
                    Ok(_) => return Some(true),
                    Err(e) => {
                        self.status = e;
                        return Some(false);
                    }
                };
                if self.mc.section.axis == SectionAxis::Custom {
                    if fea_problem::section::Plane::new([0.0; 3], [v[1], v[2], v[3]]).is_err() {
                        self.status = "The normal cannot be zero.".into();
                        return Some(false);
                    }
                    self.mc.section.normal = [v[1], v[2], v[3]];
                }
                if self.problem.analysis_dim() == 3 {
                    self.mc.section.position = Some(v[0]);
                }
                self.mc.section.line = Some([v[4], v[5], v[6], v[7]]);
                self.dirty = true;
                Some(true)
            }
            _ => None,
        }
    }
}
