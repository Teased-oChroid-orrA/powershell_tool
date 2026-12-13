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

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::{ctl, temp};
    use super::super::PlateEdgeSession;
    use super::*;
    use crate::gpu_viewer::editor::authoring::Authoring;

    #[test]
    fn it_gives_the_plate_edge_windows_governing_allowable() {
        let e = ctl(|c| evaluate(&PlateEdgeInputs::default().to_json("plate"), c)).unwrap();
        let mut window = PlateEdgeSession::new(PlateEdgeInputs::default(), "plate".into(), temp("plate").join("case.json"));
        let started = std::time::Instant::now();
        while window.verdict().starts_with("Computing") || window.verdict().starts_with("Not computed.") {
            assert!(started.elapsed().as_secs() < 120, "the allowables never answered");
            window.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let allowable = e.governing.split(": ").nth(1).and_then(|s| s.split(" lbf").next()).unwrap();
        assert!(window.verdict().contains(allowable), "{} against {}", e.governing, window.verdict());
        assert_eq!(e.verdict, Verdict::NoMargin);
    }
}
