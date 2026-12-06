//! Multi-case analysis in the solid editor (#44, #234): solve every load case in one run, combine cases with factors, compare
//! and envelope them, read a probe in every result, cut the model with a plane. The numbers come from
//! `fea_problem::{case_set, probe, section}` in the problem's own unit system, which is also the system the cards print in.
//!
//! This file holds the state, the actions and the viewport side (the scene of the chosen result source, the probe marker and the
//! cut plane); `multi_cards.rs` holds the inspector cards and the value cards, `multi_cut.rs` clips the scene at the cut plane.
use super::*;
use crate::gpu_viewer::{
    editor::authoring::{Overlay, OverlayKind},
    scene::ScalarField,
};
use fea_core::locate::Locator;
use fea_problem::{
    case_export::{ExportRequest, LineSpec},
    case_set::{self, CaseSet, Data, EntryKind},
    case_store,
    margin::{self, Strength},
    probe::Probe,
    section::{Plane, Section},
    Field,
};
use std::cell::RefCell;

/// The inspector tab of the multi-case card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiTab {
    Cases,
    Envelope,
    Probe,
    Section,
}

/// What the viewport colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Case,
    Combination,
    Envelope,
    /// The difference of two results.
    Diff,
    /// The margin of safety (`Multi::strength`) at every node: the smallest over all results.
    Margin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvView {
    Max,
    Min,
    /// Which result gives the maximum.
    Governing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProbeKind {
    #[default]
    Node,
    Element,
    Point,
}

/// A plane normal to an axis, or any plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SectionAxis {
    X,
    Y,
    Z,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MultiAct {
    SolveAll,
    Tab(MultiTab),
    Source(SourceKind),
    /// Show entry `.0` (cases first, then combinations).
    Show(usize),
    EnvView(EnvView),
    EnvElement(bool),
    /// Colour the model by the margin of safety against this strength (the smallest over all results).
    Margin(Strength),
    DiffA(usize),
    DiffB(usize),
    NewCombination,
    RemoveCombination(usize),
    ProbeKind(ProbeKind),
    /// The next click in the viewport places the probe.
    ProbePick,
    SectionAxis(SectionAxis),
    /// Plot (or stop plotting) entry `.0` along the section line.
    PlotEntry(usize),
    /// Back to the single-case result of the last solve.
    ShowSingle,
    /// Write the case set as files beside the model.
    Export,
}

/// Points along the section line, for the plot and the exported profile.
pub(super) const PROFILE_SAMPLES: usize = 60;

/// Where the probe reads.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum ProbeAt {
    Node(usize),
    Element(usize),
    Point([f64; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct SectionSpec {
    pub axis: SectionAxis,
    /// Axis planes: the coordinate along the axis. Custom: the distance of the plane from the origin along its normal.
    pub position: Option<f64>,
    pub normal: [f64; 3],
    /// The line in the plane `(u0, v0, u1, v1)`, `None`: along `v` through the middle of the cut.
    pub line: Option<[f64; 4]>,
}

impl Default for SectionSpec {
    fn default() -> Self {
        Self { axis: SectionAxis::X, position: None, normal: [1.0, 0.0, 0.0], line: None }
    }
}

/// The version of the `view` key a model file may carry.
pub(super) const VIEW_VERSION: u32 = 1;

/// The places on a model that its file keeps (`saved.rs`): the probe, the cut with its line, and the plotted results.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Places {
    pub version: u32,
    pub probe_kind: ProbeKind,
    pub probe: Option<ProbeAt>,
    /// The fingerprint of the mesh a node or element probe counts in.
    pub probe_mesh: Option<String>,
    pub section: SectionSpec,
    pub plotted: BTreeSet<usize>,
}

impl Places {
    pub fn is_empty(&self) -> bool {
        self.probe.is_none() && self.section == SectionSpec::default() && self.plotted.is_empty()
    }
}

pub(super) struct Multi {
    pub set: Option<Arc<CaseSet>>,
    pub(super) worker: Worker<CaseSet>,
    /// The viewport shows the multi-case source (else the single result or the model).
    pub show: bool,
    pub tab: MultiTab,
    pub kind: SourceKind,
    /// The shown entry of a case or combination source.
    pub entry: usize,
    pub env: EnvView,
    pub env_element: bool,
    /// The strength the margin of safety compares with.
    pub strength: Strength,
    pub diff: (usize, usize),
    pub probe_kind: ProbeKind,
    pub probe: Option<ProbeAt>,
    pub pick_armed: bool,
    /// For a probe read back from a file with no results yet: the fingerprint of the mesh it counts in.
    probe_mesh: Option<String>,
    pub section: SectionSpec,
    pub plotted: BTreeSet<usize>,
    /// Point location on the shared mesh, built when first needed.
    locator: RefCell<Option<Locator>>,
    /// Corners of the shared mesh's bounding box and the nodes a click can pick.
    pub(super) bbox: Option<([f64; 3], [f64; 3])>,
    pick_nodes: Vec<usize>,
}

impl Multi {
    pub fn new() -> Self {
        Self {
            set: None,
            worker: Worker::new("solid-cases"),
            show: false,
            tab: MultiTab::Cases,
            kind: SourceKind::Case,
            entry: 0,
            env: EnvView::Max,
            env_element: false,
            strength: Strength::Yield,
            diff: (0, 1),
            probe_kind: ProbeKind::Node,
            probe: None,
            pick_armed: false,
            probe_mesh: None,
            section: SectionSpec::default(),
            plotted: BTreeSet::new(),
            locator: RefCell::new(None),
            bbox: None,
            pick_nodes: Vec::new(),
        }
    }

    /// Drop the probe, the cut and the plotted choice (another model replaced this one).
    pub(super) fn forget_places(&mut self) {
        let fresh = Self::new();
        (self.probe, self.probe_mesh, self.pick_armed, self.section, self.plotted) = (fresh.probe, fresh.probe_mesh, fresh.pick_armed, fresh.section, fresh.plotted);
    }

    /// Place the probe (or take it away).
    pub(super) fn set_probe(&mut self, at: Option<ProbeAt>) {
        if self.probe != at {
            self.probe = at;
            self.probe_mesh = None;
        }
    }

    /// The fingerprint of the mesh a node or element probe counts in.
    fn counted_in(&self) -> Option<String> {
        self.probe_mesh.clone().or_else(|| self.set.as_ref().and_then(|s| s.mesh()).map(case_store::mesh_fingerprint))
    }

    pub(super) fn places(&self) -> Places {
        let counted = matches!(self.probe, Some(ProbeAt::Node(_) | ProbeAt::Element(_)));
        Places { version: VIEW_VERSION, probe_kind: self.probe_kind, probe: self.probe, probe_mesh: counted.then(|| self.counted_in()).flatten(), section: self.section, plotted: self.plotted.clone() }
    }

    /// Put back the places a file kept; `now` is the fingerprint of the mesh of the model's results, if there are any. A
    /// node or element probe is dropped when that is another mesh; with no results it waits with the fingerprint of its own.
    pub(super) fn restore_places(&mut self, places: Places, now: Option<String>) {
        let counted = matches!(places.probe, Some(ProbeAt::Node(_) | ProbeAt::Element(_)));
        let other_mesh = counted && now.is_some() && now != places.probe_mesh;
        self.probe_kind = places.probe_kind;
        self.probe = places.probe.filter(|_| !other_mesh);
        self.probe_mesh = if counted && now.is_none() { places.probe_mesh } else { None };
        self.pick_armed = false;
        self.section = places.section;
        self.plotted = places.plotted;
    }

    /// The cut position, the section line and a point probe are lengths held beside the model. The model changed from
    /// `before` to `now`: carry them through a unit conversion, which changes the unit system and the mesh size together.
    /// Declaring other units changes no number, so it moves nothing.
    pub(super) fn follow_units(&mut self, before: &Problem, now: &Problem) {
        let k = before.units.length_m() / now.units.length_m();
        if before.units == now.units || (now.mesh.size - before.mesh.size * k).abs() > 1e-9 * now.mesh.size.abs() {
            return;
        }
        let position = self.section.position.iter_mut();
        let line = self.section.line.iter_mut().flatten();
        let point = match &mut self.probe {
            Some(ProbeAt::Point(p)) => Some(p),
            _ => None,
        };
        position.chain(line).chain(point.into_iter().flatten()).for_each(|v| *v *= k);
    }
}

/// A result figure for a table or a label: four significant digits (a field value, not an input to edit).
pub(super) fn sig(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v}");
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-3..6).contains(&mag) {
        format!("{v:.3e}")
    } else {
        format!("{v:.*}", (3 - mag).clamp(0, 6) as usize)
    }
}

fn norm_key(p: &Problem) -> Problem {
    Problem { combinations: Vec::new(), active_case: 0, case_features: Vec::new(), ..p.clone() }
}

impl SolidSession {
    // ------------------------------------------------------------------ running

    /// Why all the load cases cannot be solved now.
    pub fn multi_availability(&self) -> Result<(), String> {
        self.solve_availability_with(true)?;
        if !self.problem.study.is_structural() {
            return Err("load cases belong to a structural study".into());
        }
        if self.problem.cases.len() < 2 {
            return Err("add a second load case first (New load case)".into());
        }
        if self.mc.worker.is_busy() {
            return Err("the load cases are already being solved".into());
        }
        Ok(())
    }

    pub(super) fn multi_solve(&mut self) {
        if let Err(e) = self.multi_availability() {
            self.status = e;
            return;
        }
        let (problem, import) = (self.problem.clone(), self.import_text());
        let tag = self.take_tag();
        let started = self.mc.worker.start_observed(tag, move |progress| {
            let step = |done: usize, total: usize, name: &str| {
                if progress.cancelled() {
                    return Err("solve cancelled".to_string());
                }
                progress.stage(format!("Solving case {} of {total}: {name}", done + 1));
                Ok(())
            };
            case_set::solve_case_set(&problem, import.as_deref(), &step, &|_| if progress.cancelled() { Err("solve cancelled".into()) } else { Ok(()) })
        });
        match started {
            Ok(()) => self.status = format!("Solving {} load cases...", self.problem.cases.len()),
            Err(e) => self.status = e,
        }
    }

    pub(super) fn poll_multi(&mut self) -> bool {
        let mut changed = false;
        if let Some((_, answer)) = self.mc.worker.poll() {
            match answer {
                Ok(set) => {
                    let solved = set.entries.iter().filter(|e| e.data.is_ok()).count();
                    let total = set.entries.len();
                    self.status = format!("{solved} of {total} results solved{}", set.entries.iter().find_map(|e| e.data.as_ref().err().map(|why| format!("; '{}': {why}", e.name))).unwrap_or_default());
                    // New results are something Save writes beside the model.
                    self.dirty |= set.mesh().is_some();
                    self.take_case_set(set);
                }
                Err(e) => self.status = format!("Solving the load cases failed: {e}"),
            }
            self.touch();
            changed = true;
        }
        changed |= self.multi_sync();
        changed
    }

    /// Show `set` (just solved, or read back from beside the model file). A point probe stays; a node or element probe
    /// stays when the new mesh is the one it counted in.
    pub(super) fn take_case_set(&mut self, set: CaseSet) {
        let total = set.entries.len();
        let keep = match self.mc.probe {
            Some(ProbeAt::Point(_)) => true,
            Some(_) => self.mc.counted_in().is_some_and(|was| set.mesh().is_some_and(|m| case_store::mesh_fingerprint(m) == was)),
            None => false,
        };
        if !keep {
            self.mc.probe = None;
        }
        self.mc.probe_mesh = None;
        self.mc.bbox = set.mesh().map(|m| {
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for p in &m.nodes {
                for a in 0..3 {
                    lo[a] = lo[a].min(p[a]);
                    hi[a] = hi[a].max(p[a]);
                }
            }
            (lo, hi)
        });
        self.mc.pick_nodes = set.mesh().map(pickable_nodes).unwrap_or_default();
        *self.mc.locator.borrow_mut() = None;
        if self.mc.kind != SourceKind::Case || self.mc.entry >= total {
            self.mc.kind = SourceKind::Case;
            self.mc.entry = 0;
        }
        self.mc.diff = (0, 1.min(total.saturating_sub(1)));
        self.mc.set = Some(Arc::new(set));
        self.mc.show = true;
        self.show_results = false;
        self.show_study = false;
    }

    /// The case results when they belong to the model as it is now.
    pub fn multi_current(&self) -> Option<&Arc<CaseSet>> {
        let set = self.mc.set.as_ref()?;
        (norm_key(&set.problem) == norm_key(&self.problem) && set.problem.combinations == self.problem.combinations).then_some(set)
    }

    /// An edit that changed only the combinations re-evaluates them on the solved cases (no new solve) when they superpose.
    fn multi_sync(&mut self) -> bool {
        let Some(set) = self.mc.set.clone() else { return false };
        if set.problem.combinations == self.problem.combinations || norm_key(&set.problem) != norm_key(&self.problem) {
            return false;
        }
        if let Some(next) = set.recombine(&self.problem) {
            if self.mc.kind == SourceKind::Combination && self.mc.entry >= next.entries.len() {
                self.mc.kind = SourceKind::Case;
                self.mc.entry = 0;
            }
            self.mc.set = Some(Arc::new(next));
            self.touch();
            return true;
        }
        false
    }

    // ------------------------------------------------------------------ actions

    pub(super) fn multi_act(&mut self, act: MultiAct) {
        match act {
            MultiAct::SolveAll => self.multi_solve(),
            MultiAct::Tab(tab) => {
                self.mc.tab = tab;
                if tab == MultiTab::Probe && self.mc.probe.is_none() {
                    let peak = self.peak_node().map(ProbeAt::Node);
                    self.mc.set_probe(peak);
                }
                self.mc.pick_armed = false;
            }
            MultiAct::Source(kind) => {
                self.mc.kind = kind;
                if let Some(set) = &self.mc.set {
                    let first = |want_combo: bool| set.entries.iter().position(|e| matches!(e.kind, EntryKind::Combination(_)) == want_combo && e.data.is_ok());
                    match kind {
                        SourceKind::Case => self.mc.entry = first(false).unwrap_or(0),
                        SourceKind::Combination => match first(true) {
                            Some(i) => self.mc.entry = i,
                            None => {
                                self.status = "No combination yet: add one under Combinations.".into();
                                self.mc.kind = SourceKind::Case;
                            }
                        },
                        _ => {}
                    }
                }
                self.mc.show = true;
            }
            MultiAct::Show(i) => {
                if let Some(e) = self.mc.set.as_ref().and_then(|s| s.entries.get(i)) {
                    self.mc.kind = if matches!(e.kind, EntryKind::Combination(_)) { SourceKind::Combination } else { SourceKind::Case };
                    self.mc.entry = i;
                    self.mc.show = true;
                }
            }
            MultiAct::EnvView(v) => {
                self.mc.env = v;
                self.mc.kind = SourceKind::Envelope;
                self.mc.show = true;
            }
            MultiAct::EnvElement(on) => {
                self.mc.env_element = on;
                self.mc.kind = SourceKind::Envelope;
                self.mc.show = true;
            }
            MultiAct::Margin(strength) => {
                self.mc.strength = strength;
                // The check is shown in the card either way; the viewport follows only when it can be worked out.
                match self.mc.set.as_ref().map(|set| set.margins(strength, &[])) {
                    Some(Ok(_)) => {
                        self.mc.kind = SourceKind::Margin;
                        self.mc.show = true;
                    }
                    Some(Err(why)) => {
                        // Nothing to colour by: leave the margin source for a case (the card shows the reason).
                        if self.mc.kind == SourceKind::Margin {
                            self.multi_act(MultiAct::Source(SourceKind::Case));
                        }
                        self.status = why;
                    }
                    None => {}
                }
            }
            MultiAct::DiffA(i) => {
                self.mc.diff.0 = i;
                self.mc.kind = SourceKind::Diff;
                self.mc.show = true;
            }
            MultiAct::DiffB(i) => {
                self.mc.diff.1 = i;
                self.mc.kind = SourceKind::Diff;
                self.mc.show = true;
            }
            MultiAct::NewCombination => self.open_card(CardForm::Combination(usize::MAX)),
            MultiAct::RemoveCombination(j) => {
                if j < self.problem.combinations.len() {
                    let name = self.problem.combinations[j].name.clone();
                    self.edit(|p| {
                        p.combinations.remove(j);
                    });
                    self.status = format!("Removed combination '{name}'.");
                }
            }
            MultiAct::ProbeKind(k) => {
                self.mc.probe_kind = k;
                let node = match self.mc.probe {
                    Some(ProbeAt::Node(i)) => Some(i),
                    _ => self.peak_node(),
                };
                let mesh_node = |n: usize| self.mc.set.as_ref().and_then(|s| s.mesh()).and_then(|m| m.nodes.get(n)).copied();
                let at = match (k, self.mc.probe) {
                    (ProbeKind::Point, Some(ProbeAt::Point(p))) => Some(ProbeAt::Point(p)),
                    (ProbeKind::Point, _) => node.and_then(mesh_node).map(ProbeAt::Point),
                    (ProbeKind::Node, Some(ProbeAt::Node(i))) => Some(ProbeAt::Node(i)),
                    (ProbeKind::Node, _) => node.map(ProbeAt::Node),
                    (ProbeKind::Element, Some(ProbeAt::Element(i))) => Some(ProbeAt::Element(i)),
                    (ProbeKind::Element, _) => Some(ProbeAt::Element(0)),
                };
                self.mc.set_probe(at);
                self.dirty |= at.is_some();
            }
            MultiAct::ProbePick => {
                self.mc.pick_armed = !self.mc.pick_armed;
                self.status = if self.mc.pick_armed { "Click the model to place the probe.".into() } else { String::new() };
            }
            MultiAct::SectionAxis(a) => {
                let s = &mut self.mc.section;
                s.axis = a;
                s.position = None;
                s.line = None;
                s.normal = match a {
                    SectionAxis::X => [1.0, 0.0, 0.0],
                    SectionAxis::Y => [0.0, 1.0, 0.0],
                    SectionAxis::Z => [0.0, 0.0, 1.0],
                    SectionAxis::Custom => [1.0, 1.0, 0.0],
                };
                self.dirty = true;
            }
            MultiAct::PlotEntry(i) => {
                if !self.mc.plotted.remove(&i) {
                    self.mc.plotted.insert(i);
                }
                self.dirty = true;
            }
            MultiAct::ShowSingle => {
                self.mc.show = false;
                self.show_results = self.current_solution().is_some();
            }
            MultiAct::Export => self.multi_export(),
        }
        self.touch();
    }

    /// The node where the shown source's von Mises is largest (where a probe starts).
    fn peak_node(&self) -> Option<usize> {
        // the governing view colours by result number: the peak is that of the envelope it summarises
        let values = if self.mc.kind == SourceKind::Envelope && self.mc.env == EnvView::Governing {
            self.mc.set.as_ref()?.envelope(Field::VonMises, &[]).ok()?.node_max
        } else {
            self.multi_values(Field::VonMises).ok()?
        };
        values.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i)
    }

    /// A viewport click while the probe is armed: the boundary node nearest the pointer.
    pub(super) fn multi_pick(&mut self, px: [f32; 2], size: [f32; 2], cam: &Camera) {
        let Some(set) = self.mc.set.clone() else { return };
        let (Some(mesh), Some((lo, hi))) = (set.mesh(), self.mc.bbox) else { return };
        let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
        let to_scene = |p: &[f64; 3]| -> [f32; 3] { std::array::from_fn(|a| ((p[a] - lo[a] - (hi[a] - lo[a]) / 2.0) / span) as f32) };
        let mut best: Option<(f32, usize)> = None;
        for &n in &self.mc.pick_nodes {
            let (ndc, _) = cam.project(to_scene(&mesh.nodes[n]));
            let p = Camera::pixel(ndc, size[0], size[1]);
            let d = ((p[0] - px[0]).powi(2) + (p[1] - px[1]).powi(2)).sqrt();
            if d <= 24.0 && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, n));
            }
        }
        match best {
            Some((_, n)) => {
                self.mc.probe_kind = ProbeKind::Node;
                self.mc.set_probe(Some(ProbeAt::Node(n)));
                self.dirty = true;
                self.mc.pick_armed = false;
                self.status = format!("Probe at node {}.", n + 1);
            }
            None => self.status = "No node near the click: click closer to the model.".into(),
        }
        self.touch();
    }

    // ------------------------------------------------------------------ the shown result

    pub(super) fn multi_entry_data(&self, i: usize) -> Option<&Data> {
        self.mc.set.as_ref()?.entries.get(i)?.data.as_ref().ok()
    }

    /// Per-node values of `field` for the shown source.
    pub(super) fn multi_values(&self, field: Field) -> Result<Vec<f64>, String> {
        let set = self.mc.set.as_ref().ok_or("no load-case results yet")?;
        let m = &self.mc;
        match m.kind {
            SourceKind::Case | SourceKind::Combination => set.node_values(m.entry, field),
            SourceKind::Diff => set.difference(m.diff.0, m.diff.1, field),
            SourceKind::Envelope | SourceKind::Margin => {
                let env = set.envelope(field, &[])?;
                let mesh = set.mesh().ok_or("no mesh")?;
                // The other fields of a margin source are the envelope maximum.
                let (view, per_element) = if m.kind == SourceKind::Margin { (EnvView::Max, false) } else { (m.env, m.env_element) };
                Ok(match (view, per_element) {
                    (EnvView::Max, false) => env.node_max,
                    (EnvView::Min, false) => env.node_min,
                    (EnvView::Governing, false) => env.node_max_entry.iter().map(|e| (*e + 1) as f64).collect(),
                    (EnvView::Max, true) => element_to_nodes(mesh, &env.elem_max),
                    (EnvView::Min, true) => element_to_nodes(mesh, &env.elem_min),
                    // result numbers are names, not quantities: they are never averaged
                    (EnvView::Governing, true) => env.node_max_entry.iter().map(|e| (*e + 1) as f64).collect(),
                })
            }
        }
    }

    /// Per-element values of `field` when the shown source is the envelope per element, else `None`.
    fn multi_element_values(&self, field: Field) -> Result<Option<Vec<f64>>, String> {
        if self.mc.kind != SourceKind::Envelope || !self.mc.env_element {
            return Ok(None);
        }
        let env = self.mc.set.as_ref().ok_or("no load-case results yet")?.envelope(field, &[])?;
        Ok(Some(match self.mc.env {
            EnvView::Max => env.elem_max,
            EnvView::Min => env.elem_min,
            EnvView::Governing => env.elem_max_entry.iter().map(|e| (*e + 1) as f64).collect(),
        }))
    }

    /// The probe's label in the viewport: the von Mises value it reads on the shown source, or, on the governing-result view,
    /// the result that governs there (a node or an element; between them there is none to name).
    pub(super) fn multi_probe_text(&self, probe: &Probe) -> String {
        let m = &self.mc;
        if m.kind == SourceKind::Envelope && m.env == EnvView::Governing {
            let entry = m.set.as_ref().and_then(|set| {
                let env = set.envelope(Field::VonMises, &[]).ok()?;
                let i = match m.probe? {
                    ProbeAt::Element(e) if m.env_element => *env.elem_max_entry.get(e)?,
                    ProbeAt::Node(n) => *env.node_max_entry.get(n)?,
                    _ => return None,
                };
                Some(set.entries.get(i)?.name.clone())
            });
            return entry.map_or("P1".into(), |name| format!("P1  governed by {name}"));
        }
        let value = match (m.probe, self.multi_element_values(Field::VonMises)) {
            (Some(ProbeAt::Element(e)), Ok(Some(v))) => v.get(e).copied(),
            _ => self.multi_values(Field::VonMises).ok().map(|v| probe.value(&v)),
        };
        value.map_or("P1".into(), |v| format!("P1  {} {}", sig(v), self.problem.units.stress()))
    }

    fn multi_displacement(&self, n: usize) -> Vec<f64> {
        let m = &self.mc;
        let u = |i: usize| self.multi_entry_data(i).map(|d| d.u().to_vec());
        match m.kind {
            SourceKind::Case | SourceKind::Combination => u(m.entry),
            SourceKind::Diff => u(m.diff.0).zip(u(m.diff.1)).map(|(a, b)| a.iter().zip(&b).map(|(x, y)| x - y).collect()),
            SourceKind::Envelope | SourceKind::Margin => None,
        }
        .unwrap_or_else(|| vec![0.0; n])
    }

    /// The title of the shown source ("1.4 Pull + 1.7 Pressure", "Envelope maximum", "Pull - Pressure").
    pub(super) fn multi_title(&self) -> String {
        let m = &self.mc;
        let name = |i: usize| m.set.as_ref().and_then(|s| s.entries.get(i)).map_or("?".to_string(), |e| e.name.clone());
        match m.kind {
            SourceKind::Case | SourceKind::Combination => name(m.entry),
            SourceKind::Diff => format!("{} - {}", name(m.diff.0), name(m.diff.1)),
            SourceKind::Margin => format!("{}, smallest over all results", m.strength.title()),
            SourceKind::Envelope => format!(
                "Envelope {}{}",
                match m.env {
                    EnvView::Max => "maximum",
                    EnvView::Min => "minimum",
                    EnvView::Governing => "governing result",
                },
                if m.env_element { " (per element)" } else { "" }
            ),
        }
    }

    /// The fields the shown source offers, the first being the primary.
    fn multi_fields(&self) -> Vec<Field> {
        let mut fields = Field::ALL.to_vec();
        let plastic = self.mc.set.as_ref().is_some_and(|s| s.entries.iter().any(|e| e.data.as_ref().ok().and_then(Data::solved).is_some_and(|s| s.plastic.is_some())));
        if plastic {
            fields.push(Field::PlasticStrain);
        }
        fields
    }

    /// Whether the viewport shows a multi-case source now.
    pub(super) fn multi_shown(&self) -> bool {
        self.mc.show && self.multi_current().is_some_and(|s| s.mesh().is_some())
    }

    /// The scene of the shown source (the section cut applied when the Section tab is open).
    pub(super) fn multi_scene(&self) -> Result<Scene, String> {
        let set = self.mc.set.as_ref().ok_or("no load-case results yet")?;
        let mesh = set.mesh().ok_or("none of the load cases solved")?;
        let mut arrays: Vec<(String, Vec<f64>)> = Vec::new();
        for f in self.multi_fields() {
            let label = if self.mc.kind == SourceKind::Envelope && self.mc.env == EnvView::Governing {
                format!("{} - governing result number", f.label())
            } else if self.mc.kind == SourceKind::Diff {
                format!("{} (difference)", f.label())
            } else {
                f.label().to_string()
            };
            arrays.push((label, self.multi_values(f)?));
        }
        if self.mc.kind == SourceKind::Margin {
            let margins = set.margins(self.mc.strength, &[])?;
            arrays.insert(0, (format!("{} (shown up to {})", self.mc.strength.title(), margin::MARGIN_SHOWN_MAX), margins.field()));
        }
        let disp = self.multi_displacement(mesh.nodes.len() * mesh.dim());
        if disp.len() != mesh.nodes.len() * mesh.dim() {
            return Err("the shown result is on a different mesh than the first case: solve all cases again".into());
        }
        let title = self.multi_title();
        let (primary_label, primary) = arrays.remove(0);
        let mut scene = Scene::from_frames(mesh, std::slice::from_ref(&disp), vec![0.0], &primary, format!("{} | {}", self.problem.name, title))?;
        scene.field_label = format!("{primary_label} | {title}");
        scene.fields = arrays.iter().map(|(n, v)| ScalarField::from_f64(n, v)).collect::<Result<_, _>>()?;
        // The element envelope: every element in its own colour, over the nodal scene built above.
        let mut elements = None;
        if self.mc.kind == SourceKind::Envelope && self.mc.env_element {
            let mut per_element = Vec::new();
            for f in self.multi_fields() {
                per_element.extend(self.multi_element_values(f)?);
            }
            if scene.colour_by_element(mesh, &per_element)? {
                elements = Some(per_element);
            } else {
                scene.field_label = format!("{} (mesh too fine to draw per element: drawn at the nodes)", scene.field_label);
            }
        }
        if self.mc.tab == MultiTab::Section && mesh.dim() == 3 {
            if let Some(plane) = self.section_plane() {
                let section = Section::cut(mesh, plane)?;
                let all: Vec<&Vec<f64>> = std::iter::once(&primary).chain(arrays.iter().map(|(_, v)| v)).collect();
                super::multi_cut::clip_and_cap(&mut scene, mesh, &section, &disp, &all, elements.as_deref())?;
            }
        }
        scene.validate()?;
        Ok(scene)
    }

    // ------------------------------------------------------------------ probe and section

    /// The probe as weights on the shared mesh.
    pub(super) fn multi_probe(&self) -> Option<Probe> {
        let set = self.mc.set.as_ref()?;
        let first = set.entries.iter().find_map(|e| e.data.as_ref().ok()?.solved())?;
        match self.mc.probe? {
            ProbeAt::Node(i) => Probe::node(&first.model.mesh, i).ok(),
            ProbeAt::Element(i) => Probe::element(&first.model.mesh, i).ok(),
            ProbeAt::Point(x) => {
                if self.mc.locator.borrow().is_none() {
                    *self.mc.locator.borrow_mut() = Some(Locator::new(&first.model));
                }
                let loc = self.mc.locator.borrow();
                Probe::point(loc.as_ref()?, &first.model, x)
            }
        }
    }

    /// Profile along `a`..`b` of entry `entry`'s field: `(distance, value)`, one run for each stretch of the line inside the
    /// model (a line across a bore has two: nothing is read, or drawn, where there is no material).
    pub(super) fn multi_profile(&self, entry: usize, field: Field, a: [f64; 3], b: [f64; 3], n: usize) -> Vec<Vec<[f64; 2]>> {
        let Some(set) = self.mc.set.as_ref() else { return Vec::new() };
        let Some(first) = set.entries.iter().find_map(|e| e.data.as_ref().ok()?.solved()) else { return Vec::new() };
        let Ok(values) = set.node_values(entry, field) else { return Vec::new() };
        if self.mc.locator.borrow().is_none() {
            *self.mc.locator.borrow_mut() = Some(Locator::new(&first.model));
        }
        let loc = self.mc.locator.borrow();
        let Some(loc) = loc.as_ref() else { return Vec::new() };
        let probes = fea_problem::probe::line_probes(loc, &first.model, a, b, n);
        probes.split(|(_, p)| p.is_none()).filter(|run| !run.is_empty()).map(|run| run.iter().filter_map(|(s, p)| Some([*s, p.as_ref()?.value(&values)])).collect()).collect()
    }

    /// The cut plane of the Section tab on the shared mesh.
    pub(super) fn section_plane(&self) -> Option<Plane> {
        let (lo, hi) = self.mc.bbox?;
        let s = &self.mc.section;
        let mid = |a: usize| 0.5 * (lo[a] + hi[a]);
        match s.axis {
            SectionAxis::Custom => {
                let n = Plane::new([0.0; 3], s.normal).ok()?;
                let d = s.position.unwrap_or_else(|| (0..3).map(|a| mid(a) * n.normal[a]).sum());
                Plane::new(n.normal.map(|v| v * d), s.normal).ok()
            }
            axis => {
                let k = axis as usize;
                Plane::at_axis(k, s.position.unwrap_or_else(|| mid(k))).ok()
            }
        }
    }

    /// The extent of the bounding box in the plane's `(u, v)` axes: `[u0, u1, v0, v1]` from the plane's origin.
    pub(super) fn section_extent(&self, plane: &Plane) -> Option<[f64; 4]> {
        let (lo, hi) = self.mc.bbox?;
        let (u, v) = plane.axes();
        let mut e = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        for corner in 0..8 {
            let p: [f64; 3] = std::array::from_fn(|a| if corner >> a & 1 == 1 { hi[a] } else { lo[a] });
            let d: [f64; 3] = std::array::from_fn(|a| p[a] - plane.origin[a]);
            let (pu, pv) = ((0..3).map(|a| d[a] * u[a]).sum::<f64>(), (0..3).map(|a| d[a] * v[a]).sum::<f64>());
            e = [e[0].min(pu), e[1].max(pu), e[2].min(pv), e[3].max(pv)];
        }
        Some(e)
    }

    /// The section line `(u0, v0, u1, v1)`: the chosen one, else along `v` through the middle of the cut.
    pub(super) fn section_line(&self, plane: &Plane) -> Option<[f64; 4]> {
        self.mc.section.line.or_else(|| {
            // along the longer side of the cut through the middle of the other (a line down the middle of a bored plate would
            // run through the bore and read nothing)
            let e = self.section_extent(plane)?;
            let (uc, vc) = (0.5 * (e[0] + e[1]), 0.5 * (e[2] + e[3]));
            Some(if e[1] - e[0] >= e[3] - e[2] { [e[0], vc, e[1], vc] } else { [uc, e[2], uc, e[3]] })
        })
    }

    /// The line the Section tab reads: its end points in the model and its four numbers, which are in the cut plane's
    /// `(u, v)` for a solid and in the model's `(x, y)` for a plane model (that has no cut face).
    pub(super) fn profile_line(&self) -> Option<([f64; 3], [f64; 3], [f64; 4])> {
        if self.problem.analysis_dim() == 3 {
            let plane = self.section_plane()?;
            let l = self.section_line(&plane)?;
            return Some((plane.point(l[0], l[1]), plane.point(l[2], l[3]), l));
        }
        let l = self.mc.section.line.or_else(|| {
            let (lo, hi) = self.mc.bbox?;
            let x = 0.5 * (lo[0] + hi[0]);
            Some([x, lo[1], x, hi[1]])
        })?;
        Some(([l[0], l[1], 0.0], [l[2], l[3], 0.0], l))
    }

    // ------------------------------------------------------------------ export

    /// Why the case set cannot be written now.
    pub fn multi_export_availability(&self) -> Result<(), String> {
        match (self.multi_current(), &self.mc.set) {
            (Some(set), _) if set.mesh().is_some() => Ok(()),
            (Some(_), _) => Err("none of the load cases solved".into()),
            (None, Some(_)) => Err("the model changed since the load cases were solved: solve them again".into()),
            (None, None) => Err("solve all load cases first".into()),
        }
    }

    /// Write the case set into `<model>-load-cases/` beside the model file, the report last so that it never lists a file
    /// that was not written.
    fn multi_export(&mut self) {
        if let Err(why) = self.multi_export_availability() {
            self.status = format!("Cannot export the load cases: {why}.");
            return;
        }
        let Some(set) = self.multi_current().cloned() else { return };
        let probe = self.multi_probe();
        let line = self.profile_line().map(|(from, to, _)| LineSpec { from, to, samples: PROFILE_SAMPLES });
        let section = if self.problem.analysis_dim() == 3 { self.section_plane() } else { None };
        let stem = self.path.file_stem().map_or("model".to_string(), |s| s.to_string_lossy().to_string());
        let dir = self.path.with_file_name(format!("{stem}-load-cases"));
        let written = set.export_files(&ExportRequest { probe: probe.as_ref(), line, section }).and_then(|files| {
            for f in files.iter().rev() {
                crate::persistence::write_derived(dir.join(&f.name), &f.text).map_err(|e| format!("{}: {e}", f.name))?;
            }
            Ok(files.len())
        });
        self.status = match written {
            Ok(n) => format!("Wrote {n} files to {}", dir.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    // ------------------------------------------------------------------ viewport overlays

    pub(super) fn multi_overlay(&self, cam: &Camera, size: [f32; 2]) -> Vec<Overlay> {
        let mut out = Vec::new();
        if !self.multi_shown() {
            return out;
        }
        let Some((lo, hi)) = self.mc.bbox else { return out };
        let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
        if span.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return out;
        }
        let px = |p: [f64; 3]| {
            let s: [f32; 3] = std::array::from_fn(|a| ((p[a] - lo[a] - (hi[a] - lo[a]) / 2.0) / span) as f32);
            let (ndc, _) = cam.project(s);
            Camera::pixel(ndc, size[0], size[1])
        };
        let fmt = crate::toolboxes::fea_workbench::model::format_number;
        if self.mc.tab == MultiTab::Probe {
            if let Some(probe) = self.multi_probe() {
                let at = px(probe.at);
                let text = self.multi_probe_text(&probe);
                out.push(Overlay { px: at, text: String::new(), kind: OverlayKind::Disc, tip: Some([at[0] + 6.0, at[1]]) });
                let label = [at[0] + 56.0, at[1] - 44.0];
                out.push(Overlay { px: at, text: String::new(), kind: OverlayKind::Line, tip: Some(label) });
                out.push(Overlay { px: label, text, kind: OverlayKind::Dimension, tip: None });
            }
        }
        if self.mc.tab == MultiTab::Section {
            if let Some(plane) = self.section_plane() {
                if let Some(e) = self.section_extent(&plane) {
                    let corners: Vec<[f32; 2]> = [(e[0], e[2]), (e[1], e[2]), (e[1], e[3]), (e[0], e[3])].iter().map(|(u, v)| px(plane.point(*u, *v))).collect();
                    for k in 0..4 {
                        out.push(Overlay { px: corners[k], text: String::new(), kind: OverlayKind::Dashes, tip: Some(corners[(k + 1) % 4]) });
                    }
                    let name = match self.mc.section.axis {
                        SectionAxis::Custom => "cut".to_string(),
                        axis => {
                            let k = axis as usize;
                            format!("cut {} = {}", ["x", "y", "z"][k], fmt(self.mc.section.position.unwrap_or(0.5 * (lo[k] + hi[k]))))
                        }
                    };
                    out.push(Overlay { px: [corners[3][0] + 6.0, corners[3][1] + 14.0], text: format!("{name} {}", self.problem.units.length()), kind: OverlayKind::Dimension, tip: None });
                }
            }
        }
        out
    }
}

/// Nodes a click can pick: every node of a plane model, the boundary nodes of a solid.
fn pickable_nodes(mesh: &Mesh) -> Vec<usize> {
    if mesh.dim() == 2 {
        return (0..mesh.nodes.len()).collect();
    }
    let mut seen = vec![false; mesh.nodes.len()];
    for f in mesh.boundary_faces() {
        for n in f.nodes {
            seen[n] = true;
        }
    }
    (0..seen.len()).filter(|i| seen[*i]).collect()
}

/// Element values drawn at the nodes: each node takes the mean of the elements around it.
fn element_to_nodes(mesh: &Mesh, elem: &[f64]) -> Vec<f64> {
    let (mut sum, mut count) = (vec![0.0; mesh.nodes.len()], vec![0.0f64; mesh.nodes.len()]);
    let mut e = 0;
    for blk in &mesh.blocks {
        for k in 0..blk.n_elems() {
            for &n in blk.elem(k) {
                sum[n] += elem[e];
                count[n] += 1.0;
            }
            e += 1;
        }
    }
    sum.iter().zip(&count).map(|(s, c)| if *c > 0.0 { s / c } else { 0.0 }).collect()
}
