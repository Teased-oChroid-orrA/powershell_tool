//! This workbench's answer for the Margin Summary: its Bushing case, its file's own fields and one spin analysis.
use super::super::bushing::file::BushingFile;
use super::super::rollup::{Check, Ctl, Evaluation, State, Verdict};
use super::file::EccentricFile;
use crate::toolboxes::bushing::model::BushingModel;
use crate::toolboxes::eccentric_bushing::model::{self, Output, Task};
use eccentric_bushing::{Control, Interrupt};
use std::path::Path;

pub(in super::super) fn evaluate(path: &Path, text: &str, ctl: &Ctl) -> Result<Evaluation, String> {
    let file = EccentricFile::from_json(text)?;
    let case = file.case_path(path);
    // The window falls back to the Bushing defaults with a note; a margin of a default joint is not this case's margin.
    let bushing_text = std::fs::read_to_string(&case).map_err(|e| format!("its Bushing case {} cannot be read ({e})", case.display()))?;
    let bushing_file = BushingFile::from_json(&bushing_text).map_err(|why| format!("its Bushing case {} is not usable: {why}", case.display()))?;
    let mut bushing = BushingModel::default();
    let skipped = bushing_file.apply(&mut bushing);
    let input = model::build_input(&bushing, &file.ui())?;
    ctl.stage("contact finite-element analysis");
    let control = Control::new(Interrupt { deadline: None, cancel: Some(ctl.cancel.clone()) }, None);
    let Output::Analysis(a) = model::run_controlled(Task::Analyze, &input, &control)? else { return Err("the analysis gave no result".into()) };
    let spins = a.margin.is_finite() && a.margin < 0.0;
    let mut e = Evaluation::new(&file.name, if !a.wall_ok || spins { Verdict::Fail } else { Verdict::Pass });
    let at = format!("offset {:.4} in", a.offset);
    let spin = if a.margin.is_finite() { a.margin } else { f64::INFINITY };
    e.checks.push(Check::new("Spin (interface friction)", Some(spin), if spins { State::Failed } else { State::Met }, at));
    e.checks.push(Check::new("Minimum wall", None, if a.wall_ok { State::Met } else { State::Failed }, format!("thin wall {:.4} in", a.wall_thin)));
    e.governing = if a.wall_ok { "Spin (interface friction)".into() } else { "Minimum wall".into() };
    e.margin = a.wall_ok.then_some(spin);
    e.skipped = skipped;
    e.depends.push(case);
    Ok(e)
}
