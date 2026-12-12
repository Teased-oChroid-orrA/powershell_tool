//! What one saved case file says when it is run again, for the Margin Summary (`crate::margins_host`).
//!
//! Every number comes from the workbench that owns the file: its own loader, its own solver and its own pass rule. The
//! per-workbench half is a `rollup.rs` beside that workbench's session, so a change to the rule is made in one place.
//! Nothing here writes a file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The worst first: this order is the table's default sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Fail,
    /// The file could not be read or evaluated, so nothing is known about it.
    Unreadable,
    Review,
    Pass,
    /// The workbench states no margin or pass rule for this case.
    NoMargin,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fail => "FAIL",
            Self::Unreadable => "UNREADABLE",
            Self::Review => "REVIEW",
            Self::Pass => "PASS",
            Self::NoMargin => "NO MARGIN",
        }
    }
    pub const ALL: [Verdict; 5] = [Verdict::Fail, Verdict::Unreadable, Verdict::Review, Verdict::Pass, Verdict::NoMargin];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Met,
    Warn,
    Failed,
    /// Information only.
    Info,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    /// Margin of safety as the solver gives it (infinite: nothing loads the check).
    pub margin: Option<f64>,
    pub state: State,
    pub note: String,
    /// The workbench shows it but leaves it out of its own verdict (a code check on a card of its own).
    pub advisory: bool,
}

impl Check {
    pub fn new(name: impl Into<String>, margin: Option<f64>, state: State, note: impl Into<String>) -> Self {
        Self { name: name.into(), margin, state, note: note.into(), advisory: false }
    }
    /// Met at a margin of zero or more.
    pub fn margin_of(name: impl Into<String>, margin: f64, note: impl Into<String>) -> Self {
        Self::new(name, Some(margin), if margin >= 0.0 { State::Met } else { State::Failed }, note)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    /// The case's own name (empty: none saved).
    pub name: String,
    pub verdict: Verdict,
    pub checks: Vec<Check>,
    /// What governs, in the workbench's words.
    pub governing: String,
    /// The margin of what governs.
    pub margin: Option<f64>,
    pub notes: Vec<String>,
    /// Inputs in the file that were not applied, so a default stood in.
    pub skipped: Vec<String>,
    /// Other files the answer was computed from.
    pub depends: Vec<PathBuf>,
}

impl Evaluation {
    pub fn new(name: &str, verdict: Verdict) -> Self {
        Self { name: name.to_string(), verdict, checks: Vec::new(), governing: String::new(), margin: None, notes: Vec::new(), skipped: Vec::new(), depends: Vec::new() }
    }

    /// The counted check with the lowest margin governs (when the workbench does not name one itself).
    pub fn govern_by_lowest(&mut self) {
        let lowest = self.checks.iter().filter(|c| !c.advisory).filter_map(|c| c.margin.map(|m| (m, c.name.clone()))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((m, name)) = lowest {
            self.governing = name;
            self.margin = Some(m);
        }
    }

    /// The rules every workbench's answer passes through before it is shown: a failed check without a margin is named
    /// when the governing margin itself holds, and a pass is never claimed over inputs that were not applied or a failing
    /// advisory check.
    pub fn finish(mut self) -> Self {
        if self.verdict == Verdict::Fail && self.margin.is_none_or(|m| m >= 0.0) {
            if let Some(c) = self.checks.iter().find(|c| c.state == State::Failed && !c.advisory) {
                self.governing = c.name.clone();
                self.margin = c.margin;
            }
        }
        if !self.skipped.is_empty() {
            self.notes.insert(0, format!("Not applied from the file (a default stood in): {}.", self.skipped.join("; ")));
            if matches!(self.verdict, Verdict::Pass | Verdict::NoMargin) {
                self.verdict = Verdict::Review;
            }
        }
        if let Some(c) = self.checks.iter().find(|c| c.advisory && c.state == State::Failed) {
            self.notes.push(format!("{} is not met. The workbench shows it on a card of its own, outside its verdict.", c.name));
            if self.verdict == Verdict::Pass {
                self.verdict = Verdict::Review;
            }
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Bushing,
    Eccentric,
    Lug,
    Preload,
    Vessel,
    Fastener,
    Thread,
    PlateEdge,
    Stackup,
    FeaProblem,
    FeaMembers,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bushing => "Bushing",
            Self::Eccentric => "Eccentric Bushing",
            Self::Lug => "Lug Analysis",
            Self::Preload => "Preload Analysis",
            Self::Vessel => "Pressure Vessel",
            Self::Fastener => "Fastener Holes",
            Self::Thread => "Thread Workbench",
            Self::PlateEdge => "Plate Edge",
            Self::Stackup => "Hole Perpendicularity",
            Self::FeaProblem => "FEA (solid)",
            Self::FeaMembers => "FEA (members)",
        }
    }

    pub fn editor(self) -> crate::gpu_viewer::EditorKind {
        use crate::gpu_viewer::EditorKind as E;
        match self {
            Self::Bushing => E::Bushing,
            Self::Eccentric => E::Eccentric,
            Self::Lug => E::Lug,
            Self::Preload => E::Preload,
            Self::Vessel => E::PressureVessel,
            Self::Fastener => E::FastenerHole,
            Self::Thread => E::Thread,
            Self::PlateEdge => E::PlateEdge,
            Self::Stackup => E::BushingStackup,
            Self::FeaProblem => E::Solid,
            Self::FeaMembers => E::Members,
        }
    }

    /// Cheap cases run first so the table fills early; the finite-element ones last.
    pub fn cost(self) -> u8 {
        match self {
            Self::Lug | Self::Eccentric => 2,
            Self::Preload | Self::PlateEdge | Self::Vessel => 1,
            _ => 0,
        }
    }

    /// Which workbench wrote this JSON, from the keys only that workbench writes. `None`: not a case file.
    pub fn detect(text: &str) -> Result<Option<Kind>, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
        let Some(o) = value.as_object() else { return Ok(None) };
        let has = |k: &str| o.contains_key(k);
        let number = |k: &str| o.get("numbers").and_then(|n| n.get(k)).is_some();
        Ok(Some(if has("bushing_case") {
            Self::Eccentric
        } else if has("dimensions") {
            Self::Fastener
        } else if has("case") && has("change") {
            Self::Thread
        } else if o.get("inputs").is_some_and(|i| i.get("members").is_some()) {
            Self::Stackup
        } else if has("plate_source") || has("pin_source") {
            Self::PlateEdge
        } else if has("nodes") && has("members") {
            Self::FeaMembers
        } else if has("geometry") && (has("supports") || has("loads")) {
            Self::FeaProblem
        } else if has("tightening_from") || has("bearing_model") || number("applied torque") || (has("numbers") && has("members")) {
            Self::Preload
        } else if has("solver") || has("flow_rule") || has("pin_body") || has("density") {
            Self::Lug
        } else if has("requirements") || has("closed_ends") || has("head_component") || (has("numbers") && has("material")) {
            Self::Vessel
        } else if has("choices") || has("housing_material") || has("bushing_material") {
            Self::Bushing
        } else {
            return Ok(None);
        }))
    }
}

/// What a running evaluation is told: the cancel flag, and where to say what it is doing.
pub struct Ctl<'a> {
    pub cancel: Arc<AtomicBool>,
    pub stage: &'a dyn Fn(&str),
}

impl Ctl<'_> {
    pub fn stage(&self, what: &str) {
        (self.stage)(what);
    }
    pub fn check(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    }
}

/// Run the case in `text` (read from `path`) again with its workbench's own solver. `Err`: it could not be evaluated.
pub fn evaluate(kind: Kind, path: &Path, text: &str, ctl: &Ctl) -> Result<Evaluation, String> {
    ctl.check()?;
    match kind {
        Kind::Bushing => super::bushing::rollup::evaluate(text),
        Kind::Eccentric => super::eccentric::rollup::evaluate(path, text, ctl),
        Kind::Lug => super::lug::rollup::evaluate(text, ctl),
        Kind::Preload => super::preload::rollup::evaluate(text, ctl),
        Kind::Vessel => super::vessel::rollup::evaluate(text),
        Kind::Fastener => super::fastener::rollup::evaluate(text),
        Kind::Thread => super::thread_workbench::rollup::evaluate(text),
        Kind::PlateEdge => super::plate_edge::rollup::evaluate(text, ctl),
        Kind::Stackup => super::stackup::rollup::evaluate(path),
        Kind::FeaProblem => {
            let problem = fea_problem::Problem::from_json(text)?;
            Ok(no_margin(&problem.name, "A finite-element problem holds no allowable, so it has no margin of safety. Open it in the FEA Workbench for its stresses."))
        }
        Kind::FeaMembers => {
            serde_json::from_str::<fea_problem::members::MemberProblem>(text).map_err(|e| format!("not a members model: {e}"))?;
            Ok(no_margin("", "A members model holds no allowable stress, so it has no margin of safety. Open it in the FEA Workbench for its results."))
        }
    }
}

fn no_margin(name: &str, why: &str) -> Evaluation {
    let mut e = Evaluation::new(name, Verdict::NoMargin);
    e.governing = "no allowable in the file".into();
    e.notes.push(why.into());
    e
}

#[cfg(test)]
pub(super) mod tests;
