//! This workbench's answer for the Margin Summary: the quick allowables (closed forms and elastic field). The case holds
//! no applied load, so there is a governing allowable and no margin.
use super::super::rollup::{Check, Ctl, Evaluation, State, Verdict};
use super::inputs::PlateEdgeInputs;

pub(in super::super) fn evaluate(text: &str, ctl: &Ctl) -> Result<Evaluation, String> {
    let (inputs, name) = PlateEdgeInputs::from_json(text)?;
    ctl.stage("allowables");
    let modes = inputs.modes_input(false).and_then(|i| edge_check::modes::analyse(&i))?;
    let mut e = Evaluation::new(&name, Verdict::NoMargin);
    let lbf = |v: Option<f64>| v.filter(|v| v.is_finite()).map_or_else(|| "no number".to_string(), |v| format!("{v:.0} lbf"));
    for r in &modes.rows {
        e.checks.push(Check::new(r.label, None, State::Info, format!("allowable {}", lbf(r.lowest()))));
    }
    e.governing = modes.governing.map(|g| &modes.rows[g]).map_or_else(|| "no mode has a number".to_string(), |r| format!("{}: {} allowable", r.label, lbf(r.lowest())));
    e.notes.push("Advisory allowables without the finite-element runs. The case holds no applied load, so no margin.".into());
    Ok(e)
}
