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
