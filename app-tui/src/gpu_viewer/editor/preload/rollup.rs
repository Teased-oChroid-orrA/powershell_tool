//! This workbench's answer for the Margin Summary: the solved joint (with the finite-element member stiffness when the
//! case asks for it) and `report::margins`, under `report::passes`.
use super::super::rollup::{Check, Ctl, Evaluation, State, Verdict};
use super::file::PreloadFile;
use crate::toolboxes::preload_analysis::{fe_check, model::PreloadModel, report};
use fastened_joint_solver::solve::SolverStatus;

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

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::{ctl, temp};
    use super::super::PreloadSession;
    use super::*;
    use crate::gpu_viewer::editor::authoring::Authoring;

    #[test]
    fn it_agrees_with_the_preload_window() {
        let separated = PreloadModel { external_load_enabled: true, external_axial_load: 1.0e6, ..Default::default() };
        let fe = PreloadModel { member_stiffness_fe: true, ..Default::default() };
        for (tag, m) in [("default", PreloadModel::default()), ("separated", separated), ("fe", fe)] {
            let file = PreloadFile::capture(&m, tag);
            let e = ctl(|c| evaluate(&file.to_json(), c)).unwrap();
            let mut window = PreloadSession::new(&file, temp(tag).join("case.json"));
            let started = std::time::Instant::now();
            while window.fe_current().is_none() && window.model().fe_input().is_some() {
                assert!(started.elapsed().as_secs() < 120, "the member FE never answered");
                window.poll();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            window.poll();
            // A case that checks no margin reads NO MARGIN here and PASS in the window.
            let passes = matches!(e.verdict, Verdict::Pass | Verdict::NoMargin);
            assert_eq!(passes, window.verdict().starts_with("PASS"), "{tag}: {:?} against {}", e.verdict, window.verdict());
            if let Some(m) = e.margin.filter(|_| e.verdict != Verdict::NoMargin) {
                assert!(window.verdict().contains(&crate::theme::fmt_margin(m)), "{tag}: {m} against {}", window.verdict());
            }
        }
    }
}
