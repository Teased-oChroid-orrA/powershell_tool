//! This workbench's answer for the Margin Summary: the same load, checks and pass rule as the window's verdict card.
use super::super::rollup::{Check, Evaluation, State, Verdict};
use super::file::BushingFile;
use crate::toolboxes::bushing::advice::{self, CheckKind, Severity};
use crate::toolboxes::bushing::BushingState;

fn state(s: Severity) -> State {
    match s {
        Severity::Pass => State::Met,
        Severity::Warn => State::Warn,
        Severity::Fail => State::Failed,
    }
}

pub(in super::super) fn evaluate(text: &str) -> Result<Evaluation, String> {
    let file = BushingFile::from_json(text)?;
    let mut st = BushingState::default();
    let skipped = file.apply(&mut st.model);
    let m = &st.model;
    let failing = m.checks.iter().filter(|c| c.severity == Severity::Fail).count();
    let mut e = Evaluation::new(&file.name, if failing == 0 { Verdict::Pass } else { Verdict::Fail });
    let mut listed = Vec::new();
    for c in &m.output.candidates {
        let kind = CheckKind::from_candidate_name(c.name);
        listed.extend(kind);
        let s = match kind {
            Some(k) => state(advice::severity_of(&m.checks, k)),
            None if c.margin >= 0.0 => State::Met,
            None => State::Warn,
        };
        let note = m.checks.iter().find(|x| Some(x.kind) == kind && x.severity != Severity::Pass).map_or_else(String::new, |x| x.detail.clone());
        e.checks.push(Check::new(c.name, Some(c.margin), s, note));
    }
    for c in m.checks.iter().filter(|c| c.severity != Severity::Pass && !listed.contains(&c.kind)) {
        e.checks.push(Check::new(c.kind.label(), None, state(c.severity), c.detail.clone()));
    }
    e.governing = m.output.governing.name.to_string();
    e.margin = Some(m.output.governing.margin);
    e.skipped = skipped;
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::temp;
    use super::super::BushingSession;
    use super::*;
    use crate::toolboxes::bushing::model::BushingModel;

    #[test]
    #[allow(clippy::field_reassign_with_default)] // the model has private fields, so no struct update
    fn it_agrees_with_the_bushing_window() {
        let mut thin = BushingModel::default();
        thin.edge_dist = 0.3;
        for (tag, m) in [("default", BushingModel::default()), ("thin", thin)] {
            let file = BushingFile::capture(&m, tag);
            let e = evaluate(&file.to_json()).unwrap();
            let window = BushingSession::new(&file, temp(tag).join("case.json"));
            assert_eq!(e.verdict == Verdict::Pass, window.failing() == 0, "{tag}");
            let governing = &window.model().output.governing;
            assert_eq!(e.checks.iter().find(|c| c.name == governing.name).and_then(|c| c.margin), Some(governing.margin), "{tag}");
        }
    }
}
