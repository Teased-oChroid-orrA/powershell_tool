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
