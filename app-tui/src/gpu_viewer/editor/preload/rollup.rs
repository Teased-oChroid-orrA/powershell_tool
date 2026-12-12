//! This workbench's answer for the Margin Summary: the solved joint (with the finite-element member stiffness when the
//! case asks for it) and `report::margins`, under `report::passes`.
use super::super::rollup::{Check, Ctl, Evaluation, State, Verdict};
use super::file::PreloadFile;
use crate::toolboxes::preload_analysis::{fe_check, model::PreloadModel, report};
use fastened_joint_solver::SolverStatus;

pub(in super::super) fn evaluate(text: &str, ctl: &Ctl) -> Result<Evaluation, String> {
    let file = PreloadFile::from_json(text)?;
    let mut m = PreloadModel::default();
    let skipped = file.apply(&mut m);
    let mut notes = Vec::new();
    if m.member_stiffness_fe {
        if let Some(input) = m.fe_input() {
            ctl.stage("member finite-element model");
            match fe_check::run_with_field(&input) {
                Ok((fe, _)) => {
                    m.set_fe_angle(fe.equivalent_angle_deg);
                }
                Err(why) => notes.push(format!("The member finite-element model failed ({why}); the cone stiffness was used.")),
            }
        }
    }
    let s = m.output.as_ref().map_err(|e| format!("invalid input: {e}"))?;
    let margins = report::margins(s);
    let separated = s.service_load.as_ref().is_some_and(|l| l.separated);
    let converged = s.status == SolverStatus::Converged;
    let verdict = if separated || margins.iter().any(|(_, m)| *m < 0.0) {
        Verdict::Fail
    } else if !converged {
        Verdict::Review
    } else if margins.is_empty() {
        Verdict::NoMargin
    } else {
        Verdict::Pass
    };
    let mut e = Evaluation::new(&file.name, verdict);
    for (name, margin) in margins {
        e.checks.push(Check::margin_of(name, margin, ""));
    }
    if separated {
        e.checks.push(Check::new("Joint stays clamped", None, State::Failed, "the members separate under the service load"));
    }
    e.govern_by_lowest();
    if e.checks.is_empty() {
        e.governing = format!("preload {:.0} lbf; no margin is checked", s.preload);
        notes.push("No strength limit, service load or slip check is entered. The workbench reads PASS on the solve alone.".into());
    }
    if !converged {
        notes.push("The solver did not converge.".into());
    }
    e.notes = notes;
    e.skipped = skipped;
    Ok(e)
}
