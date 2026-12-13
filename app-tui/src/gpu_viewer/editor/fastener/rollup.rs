//! This workbench's answer for the Margin Summary. It states no margin of safety: a case passes when every geometry
//! result is valid (the window's own rule, `cards::geometry_valid`).
use super::super::rollup::{Check, Evaluation, State, Verdict};
use super::file::FastenerFile;
use crate::toolboxes::fastener_hole::model::{FastenerHoleModel, HoleType};

pub(in super::super) fn evaluate(text: &str) -> Result<Evaluation, String> {
    let file = FastenerFile::from_json(text)?;
    let mut m = FastenerHoleModel::default();
    let skipped = file.apply(&mut m);
    let mut e = Evaluation::new(&file.name, if super::cards::geometry_valid(&m) { Verdict::Pass } else { Verdict::Fail });
    let met = |ok: bool| if ok { State::Met } else { State::Failed };
    for (name, web) in [("Edge web", m.edge_web), ("Pitch web", m.pitch_web)] {
        if let Some(w) = web {
            e.checks.push(Check::new(name, None, met(w.clear()), format!("minimum {:.4} in", w.minimum)));
        }
    }
    match m.hole_type {
        HoleType::Regular => e.checks.push(Check::new("Companion hole", None, met(m.regular_secondary.is_ok()), m.regular_secondary.as_ref().err().map_or_else(String::new, ToString::to_string))),
        HoleType::Countersunk => {
            for (name, why) in [("Primary countersink", m.countersink_primary.as_ref().err().map(ToString::to_string)), ("Secondary countersink", m.countersink_secondary.as_ref().err().map(ToString::to_string))] {
                e.checks.push(Check::new(name, None, met(why.is_none()), why.unwrap_or_default()));
            }
            if let Some(k) = m.knife_edge {
                e.checks.push(Check::new("Knife edge", None, met(k.clear), format!("minimum {:.4} in", k.minimum)));
            }
        }
    }
    e.governing = e.checks.iter().find(|c| c.state == State::Failed).map_or_else(|| "hole geometry (no margin of safety)".to_string(), |c| c.name.clone());
    e.notes.push("Geometry pass or fail only; the edge-distance estimate is advisory and is not run here.".into());
    e.skipped = skipped;
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::temp;
    use super::super::FastenerSession;
    use super::*;

    #[test]
    fn it_agrees_with_the_fastener_window() {
        let good = FastenerFile::capture(&FastenerHoleModel::default(), "default");
        let mut bad = good.clone();
        bad.dimensions.insert("edge distance".into(), [0.05, 0.05, 0.05]);
        assert_eq!(evaluate(&bad.to_json()).unwrap().verdict, Verdict::Fail);
        for (tag, file) in [("default", good), ("short edge", bad)] {
            let e = evaluate(&file.to_json()).unwrap();
            let window = FastenerSession::new(&file, temp(tag).join("case.json"));
            assert_eq!(e.verdict == Verdict::Pass, window.valid() && e.skipped.is_empty(), "{tag}: {e:?}");
        }
    }
}
