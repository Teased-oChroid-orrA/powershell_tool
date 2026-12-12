//! This workbench's answer for the Margin Summary: the capacity screen of the case's changed state (what the window's
//! result card shows), as its "Capacity / load" less one.
use super::super::rollup::{Check, Evaluation, State, Verdict};
use super::{strength, File};

pub(in super::super) fn evaluate(text: &str) -> Result<Evaluation, String> {
    let file: File = serde_json::from_str(text).map_err(|e| format!("not a thread case: {e}"))?;
    file.validate()?;
    let base = strength::compute(&file.case).map_err(str::to_string)?;
    let changed_case = file.changed();
    let changed = strength::compute(&changed_case).map_err(str::to_string)?;
    let load = changed_case.axial_load;
    let ms = |lbf: f64| (load > 0.0).then(|| lbf / load - 1.0);
    let margin = changed.governing.as_ref().and_then(|g| ms(g.lbf));
    let mut e = Evaluation::new(&file.name, match margin {
        Some(m) if m >= 0.0 => Verdict::Pass,
        Some(_) => Verdict::Fail,
        None => Verdict::NoMargin,
    });
    for r in &changed.rows {
        let m = ms(r.lbf);
        let state = match m {
            Some(m) if m < 0.0 => State::Failed,
            Some(_) => State::Met,
            None => State::Info,
        };
        e.checks.push(Check::new(r.name, m, state, format!("capacity {:.0} lbf, load {load:.0} lbf", r.lbf)));
    }
    if let Some(g) = &base.governing {
        e.checks.push(Check { advisory: true, ..Check::new(format!("Before the change: {}", g.name), ms(g.lbf), State::Info, format!("capacity {:.0} lbf", g.lbf)) });
    }
    e.governing = changed.governing.as_ref().map_or_else(|| "assembly capacity incomplete".to_string(), |g| g.name.to_string());
    e.margin = margin;
    e.notes.push(format!("Margin is capacity / load - 1 after the case's change ({}); no safety factor, preload or fatigue is included.", file.change.label()));
    e.notes.extend(changed.missing.iter().map(|m| format!("Missing: {m}")));
    Ok(e)
}
