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

#[cfg(test)]
pub(in super::super) fn default_case_json() -> String {
    serde_json::to_string(&File::new()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::temp;
    use super::super::ThreadSession;
    use super::*;

    #[test]
    fn it_gives_the_thread_windows_capacity_over_load() {
        let mut heavy = File::new();
        heavy.case.axial_load = 1.0e6;
        for (tag, file, want) in [("default", File::new(), None), ("heavy", heavy, Some(Verdict::Fail))] {
            let text = serde_json::to_string(&file).unwrap();
            let path = temp(tag).join("case.json");
            std::fs::write(&path, &text).unwrap();
            ThreadSession::open(&path).unwrap();
            let e = evaluate(&text).unwrap();
            let governing = strength::compute(&file.changed()).unwrap().governing.unwrap();
            assert_eq!(e.margin, Some(governing.lbf / file.case.axial_load - 1.0), "{tag}");
            assert_eq!(e.governing, governing.name, "{tag}");
            if let Some(v) = want {
                assert_eq!(e.verdict, v);
            }
        }
    }
}
