//! This workbench's answer for the Margin Summary: the window's analysis run once, and its own verdict over the checks.
use super::super::rollup::{Check, Ctl, Evaluation, State, Verdict};
use super::file::LugFile;
use crate::toolboxes::lug_analysis::model::{self, LugUiModel, Status};

pub(in super::super) fn evaluate(text: &str, ctl: &Ctl) -> Result<Evaluation, String> {
    let file = LugFile::from_json(text)?;
    let mut m = LugUiModel::default();
    let skipped = file.apply(&mut m);
    let input = m.input()?;
    ctl.stage("contact finite-element analysis");
    let run = model::run(&input, None).0?;
    let answer = super::cards::verdict(&run.checks);
    let mut e = Evaluation::new(
        &file.name,
        match answer.word {
            "PASS" => Verdict::Pass,
            "REVIEW" => Verdict::Review,
            _ => Verdict::Fail,
        },
    );
    for c in &run.checks {
        let state = match c.status {
            Status::Pass => State::Met,
            Status::Warn => State::Warn,
            Status::Fail => State::Failed,
            Status::Info => State::Info,
        };
        e.checks.push(Check::new(c.name, c.margin, state, c.detail.clone()));
    }
    e.govern_by_lowest();
    if e.governing.is_empty() {
        e.governing = answer.because;
    }
    e.notes = run.notes;
    e.skipped = skipped;
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::{ctl, temp};
    use super::super::LugSession;
    use super::*;
    use crate::gpu_viewer::editor::authoring::Authoring;

    #[test]
    fn it_agrees_with_the_lug_window() {
        let base = LugUiModel { plastic: false, ..Default::default() };
        let heavy = LugUiModel { load: base.load * 40.0, ..base.clone() };
        for (tag, m) in [("default", base), ("heavy", heavy)] {
            let file = LugFile::capture(&m, tag);
            let e = ctl(|c| evaluate(&file.to_json(), c)).unwrap();
            let mut window = LugSession::new(&file, temp(tag).join("case.json"));
            let started = std::time::Instant::now();
            while window.current_run().is_none() && window.error().is_none() {
                assert!(started.elapsed().as_secs() < 300, "the analysis never answered");
                window.poll();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(window.verdict().starts_with(e.verdict.label()), "{tag}: {:?} against {}", e.verdict, window.verdict());
        }
    }
}
