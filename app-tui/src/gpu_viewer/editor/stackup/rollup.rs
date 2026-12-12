//! This workbench's answer for the Margin Summary: each member's feasibility status from the same solver run the window
//! makes when it opens the case. There is no margin of safety.
use super::super::rollup::{Check, Evaluation, State, Verdict};
use super::{stackup, StackupSession};
use bushing_solver::stackup::{ErrorKind, Status};
use std::path::Path;

pub(in super::super) fn evaluate(path: &Path) -> Result<Evaluation, String> {
    // `open` only reads the file.
    let session = StackupSession::open(path)?;
    let result = match stackup::calculate(&session.inputs) {
        Ok(r) => r,
        Err(err) if err.kind == ErrorKind::Infeasible => {
            let mut e = Evaluation::new("", Verdict::Fail);
            e.governing = err.message.to_string();
            e.checks.push(Check::new(err.parameter.to_string(), None, State::Failed, err.message.to_string()));
            return Ok(e);
        }
        Err(err) => return Err(format!("invalid input ({}): {}", err.parameter, err.message)),
    };
    let mut e = Evaluation::new("", Verdict::Pass);
    for layer in &result.layers {
        let name = session.inputs.members.iter().find(|m| m.id == layer.id).map_or_else(|| format!("Member {}", layer.id), |m| m.name.clone());
        let state = match layer.status {
            Status::Feasible => State::Met,
            Status::Informational => State::Info,
            Status::Incomplete | Status::ReviewRequired => State::Warn,
            Status::Infeasible => State::Failed,
        };
        e.checks.push(Check::new(name, None, state, format!("{:?}: {}", layer.status, layer.governing)));
    }
    if e.checks.iter().any(|c| c.state == State::Failed) {
        e.verdict = Verdict::Fail;
    } else if e.checks.iter().any(|c| c.state == State::Warn) {
        e.verdict = Verdict::Review;
    }
    e.governing = e.checks.iter().find(|c| c.state == State::Failed).or_else(|| e.checks.iter().find(|c| c.state == State::Warn)).map_or_else(|| "every member is feasible (no margin of safety)".to_string(), |c| format!("{}: {}", c.name, c.note));
    Ok(e)
}

#[cfg(test)]
pub(in super::super) fn default_case_json() -> String {
    serde_json::to_string(&super::StackupFile { version: 3, inputs: Default::default() }).unwrap()
}

#[cfg(test)]
mod tests {
    use super::super::super::rollup::tests::temp;
    use super::super::StackupFile;
    use super::*;

    #[test]
    fn it_reads_every_member_status_from_the_stackup_solver() {
        let path = temp("stackup").join("case.json");
        std::fs::write(&path, serde_json::to_string(&StackupFile { version: 3, inputs: Default::default() }).unwrap()).unwrap();
        let session = StackupSession::open(&path).unwrap();
        let result = stackup::calculate(&session.inputs).unwrap();
        let e = evaluate(&path).unwrap();
        assert_eq!(e.checks.len(), result.layers.len());
        let bad = result.layers.iter().any(|l| l.status == Status::Infeasible);
        assert_eq!(e.verdict == Verdict::Fail, bad);
        assert_eq!(e.margin, None);
    }
}
