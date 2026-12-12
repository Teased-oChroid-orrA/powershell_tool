//! This workbench's answer for the Margin Summary: the failure checks under `report::passes` (its verdict), with the code
//! check and the line run it shows on cards of their own listed beside them.
use super::super::rollup::{Check, Evaluation, Verdict};
use super::file::VesselFile;
use crate::toolboxes::pressure_vessel::{model::PressureVesselModel, report::passes};

pub(in super::super) fn evaluate(text: &str) -> Result<Evaluation, String> {
    let file = VesselFile::from_json(text)?;
    let mut m = PressureVesselModel::default();
    let skipped = file.apply(&mut m);
    m.geometry.map_err(|e| format!("invalid geometry: {e:?}"))?;
    m.pressure.map_err(|e| format!("invalid pressure: {e:?}"))?;
    if m.rows.is_empty() {
        return Err("no failure check could be evaluated".into());
    }
    let mut e = Evaluation::new(&file.name, if m.rows.iter().all(passes) { Verdict::Pass } else { Verdict::Fail });
    for r in &m.rows {
        e.checks.push(Check::margin_of(r.name, r.margin, format!("{:.0} psi against {:.0} psi", r.applied, r.allowable)));
    }
    if let Some(margin) = m.heads.margin() {
        e.checks.push(Check { advisory: true, ..Check::margin_of("ASME code check (UG-27 / UG-32)", margin, m.head.component.label()) });
    }
    match &m.line_result {
        Some(Ok(line)) => {
            let g = line.governing();
            e.checks.push(Check { advisory: true, ..Check::margin_of(format!("Line run ({:?})", g.criterion), g.margin, "") });
        }
        Some(Err(why)) => e.notes.push(format!("The line run did not solve: {why}")),
        None => {}
    }
    e.govern_by_lowest();
    e.skipped = skipped;
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::temp;
    use super::super::VesselSession;
    use super::*;

    #[test]
    fn it_agrees_with_the_vessel_window() {
        let burst = PressureVesselModel { internal_pressure: 1.0e5, ..Default::default() };
        for (tag, m) in [("default", PressureVesselModel::default()), ("burst", burst)] {
            let file = VesselFile::capture(&m, tag);
            let e = evaluate(&file.to_json()).unwrap();
            let window = VesselSession::new(&file, temp(tag).join("case.json"));
            // Advisory code checks can turn PASS into REVIEW here; they are outside the window's verdict.
            let counted = e.checks.iter().filter(|c| !c.advisory).all(|c| c.margin.is_some_and(|m| m >= 0.0) || c.state != super::super::super::rollup::State::Failed);
            assert_eq!(counted, window.verdict().starts_with("PASS"), "{tag}: {:?} against {}", e.verdict, window.verdict());
            assert_eq!(e.verdict == Verdict::Fail, window.verdict().starts_with("REVIEW"), "{tag}");
            assert!(window.verdict().contains(&format!("{} governs", e.governing)), "{tag}: {} against {}", e.governing, window.verdict());
        }
    }
}
