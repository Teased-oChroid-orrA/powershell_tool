use super::*;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// An empty folder of this test's own.
pub(in super::super) fn temp(tag: &str) -> PathBuf {
    let thread = format!("{:?}", std::thread::current().id()).replace(['(', ')'], "");
    let d = std::env::temp_dir().join(format!("rollup-{}-{thread}-{}", std::process::id(), tag.replace(' ', "-")));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Run `f` with a `Ctl` nobody cancels.
pub(in super::super) fn ctl<T>(f: impl FnOnce(&Ctl) -> T) -> T {
    f(&Ctl { cancel: Arc::new(AtomicBool::new(false)), stage: &|_| {} })
}

/// The default case of every workbench, as that workbench writes it.
fn defaults() -> Vec<(Kind, String)> {
    use crate::gpu_viewer::editor as ed;
    let dir = temp("defaults");
    let ecc = ed::eccentric::file::EccentricFile::new("cam", "bush.json", &Default::default());
    vec![
        (Kind::Bushing, ed::bushing::file::BushingFile::capture(&Default::default(), "b").to_json()),
        (Kind::Eccentric, ecc.to_json()),
        (Kind::Lug, ed::lug::file::LugFile::capture(&Default::default(), "l").to_json()),
        (Kind::Preload, ed::preload::file::PreloadFile::capture(&Default::default(), "p").to_json()),
        (Kind::Vessel, ed::vessel::file::VesselFile::capture(&Default::default(), "v").to_json()),
        (Kind::Fastener, ed::fastener::file::FastenerFile::capture(&Default::default(), "f").to_json()),
        (Kind::PlateEdge, ed::plate_edge::inputs::PlateEdgeInputs::default().to_json("e")),
        (Kind::Thread, ed::thread_workbench::rollup::default_case_json()),
        (Kind::Stackup, ed::stackup::rollup::default_case_json()),
        (Kind::FeaProblem, fea_problem::templates::blank().to_json().unwrap()),
        (Kind::FeaMembers, serde_json::to_string(&fea_problem::members::MemberProblem::default()).unwrap()),
    ]
    .into_iter()
    .inspect(|(kind, text)| std::fs::write(dir.join(format!("{kind:?}.json")), text).unwrap())
    .collect()
}

#[test]
fn each_workbenchs_file_is_recognised_as_its_own() {
    for (kind, text) in defaults() {
        assert_eq!(Kind::detect(&text), Ok(Some(kind)), "{text}");
    }
    assert_eq!(Kind::detect("{\"hello\": 1}"), Ok(None));
    assert_eq!(Kind::detect("[1, 2]"), Ok(None));
    assert!(Kind::detect("{ half").is_err());
}

#[test]
fn a_pass_is_never_claimed_over_skipped_inputs_or_a_failing_advisory_check() {
    let mut e = Evaluation::new("", Verdict::Pass);
    e.skipped = vec!["edge".into()];
    let e = e.finish();
    assert_eq!(e.verdict, Verdict::Review);
    assert!(e.notes[0].contains("edge"));

    let mut e = Evaluation::new("", Verdict::Pass);
    e.checks.push(Check { advisory: true, ..Check::margin_of("code", -0.1, "") });
    assert_eq!(e.finish().verdict, Verdict::Review);

    let mut e = Evaluation::new("", Verdict::Fail);
    e.checks.push(Check::margin_of("bearing", 0.5, ""));
    e.checks.push(Check::new("clamped", None, State::Failed, ""));
    e.govern_by_lowest();
    let e = e.finish();
    assert_eq!((e.governing.as_str(), e.margin), ("clamped", None));
}

#[test]
fn the_worst_verdict_sorts_first() {
    let mut v = Verdict::ALL;
    v.sort();
    assert_eq!(v, [Verdict::Fail, Verdict::Unreadable, Verdict::Review, Verdict::Pass, Verdict::NoMargin]);
}

#[test]
fn a_finite_element_file_has_no_margin_and_a_cancelled_run_does_nothing() {
    for (kind, text) in defaults().into_iter().filter(|(k, _)| matches!(k, Kind::FeaProblem | Kind::FeaMembers)) {
        let e = ctl(|c| evaluate(kind, Path::new("x.json"), &text, c)).unwrap();
        assert_eq!(e.verdict, Verdict::NoMargin);
    }
    let cancel = Arc::new(AtomicBool::new(true));
    assert_eq!(evaluate(Kind::Bushing, Path::new("x.json"), "{}", &Ctl { cancel, stage: &|_| {} }), Err("cancelled".to_string()));
}
