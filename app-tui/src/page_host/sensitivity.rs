//! Background local sensitivity runner (+/-5% central difference over a session's `Authoring::study()`)
//! and the `DockItem::Bars` card it produces for `page_host::bridge`.

use crate::gpu_viewer::controller::{PageAct, UiAction};
use crate::gpu_viewer::editor::authoring::{Card, Relevance, Study};
use crate::gpu_viewer::editor::session::Tone;
use crate::gpu_viewer::menu::Entry;
use crate::gpu_viewer::ui::{Bar, DockItem};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// Relative perturbation (+/-5%) for non-zero inputs.
const REL_STEP: f64 = 0.05;
/// Absolute perturbation when the nominal input is zero.
const ZERO_STEP: f64 = 0.01;

/// One bar of the sensitivity tornado chart.
#[derive(Clone, Debug, PartialEq)]
pub struct SensitivityBar {
    pub label: String,
    /// Estimated change in margin for a +5% (or +ZERO_STEP) perturbation.
    pub delta: f64,
    /// Governing check / mode name at the perturbed point.
    pub governing: String,
}

/// Completed (or cancelled) sensitivity run output.
#[derive(Clone, Debug, PartialEq)]
pub struct SensitivityResult {
    pub margin_name: String,
    pub baseline: Option<f64>,
    pub bars: Vec<SensitivityBar>,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

struct RunningJob {
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicUsize>,
    total: usize,
    rx: Receiver<SensitivityResult>,
}

/// Owns the background sensitivity thread, progress, cancellation, and stale state for `Bridge`.
pub struct SensitivityRunner {
    supported: bool,
    running: Option<RunningJob>,
    result: Option<SensitivityResult>,
    stale: bool,
    run_inputs: Option<(bool, Vec<Card>)>,
}

impl SensitivityRunner {
    pub fn new(supported: bool) -> Self {
        Self { supported, running: None, result: None, stale: false, run_inputs: None }
    }

    pub fn is_supported(&self) -> bool {
        self.supported
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn is_stale(&self) -> bool {
        self.stale
    }

    pub fn result(&self) -> Option<&SensitivityResult> {
        self.result.as_ref()
    }

    pub fn progress(&self) -> Option<(usize, usize)> {
        self.running.as_ref().map(|j| (j.done.load(Ordering::Relaxed), j.total))
    }

    /// Start a new background sensitivity run, cancelling any in-flight run first.
    pub fn start(&mut self, study: Study, si: bool, inputs: Vec<Card>) {
        self.cancel();
        self.stale = false;
        self.run_inputs = Some((si, inputs));
        let cancel = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicUsize::new(0));
        let total = study.knobs.len();
        let (tx, rx) = mpsc::channel();
        let cancel_c = Arc::clone(&cancel);
        let done_c = Arc::clone(&done);
        std::thread::spawn(move || {
            let res = compute_study(&study, &cancel_c, &done_c);
            let _ = tx.send(res);
        });
        self.running = Some(RunningJob { cancel, done, total, rx });
    }

    /// Request cancellation of the active run (non-blocking).
    pub fn cancel(&mut self) {
        if let Some(job) = &self.running {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Poll the background thread; returns `true` if a run finished.
    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.running else { return false };
        match job.rx.try_recv() {
            Ok(res) => {
                self.running = None;
                if !res.cancelled || !res.bars.is_empty() {
                    self.result = Some(res);
                }
                true
            }
            Err(TryRecvError::Disconnected) => {
                self.running = None;
                true
            }
            Err(TryRecvError::Empty) => false,
        }
    }

    /// Mark the current result stale when the model's inputs change (ignoring pure US/SI display toggles).
    pub fn check_stale(&mut self, si: bool, inputs: &[Card]) {
        let Some((run_si, run_cards)) = &mut self.run_inputs else { return };
        if *run_si != si {
            *run_si = si;
            *run_cards = inputs.to_vec();
        } else if run_cards.as_slice() != inputs {
            self.stale = true;
        }
    }

    /// Build the Sensitivity `Card` for `workbench.results`, or `None` if this session has no `Study`.
    pub fn card(&self) -> Option<Card> {
        if !self.supported {
            return None;
        }
        let mut items = Vec::new();
        let mut card = if let Some(job) = &self.running {
            let done = job.done.load(Ordering::Relaxed);
            items.push(DockItem::Chips {
                label: format!("Running {done} / {}\u{2026}", job.total),
                chips: vec![Entry::new("Cancel", "", UiAction::Page(PageAct::CancelSensitivity))],
            });
            if let Some(res) = &self.result {
                if !res.bars.is_empty() {
                    items.push(bars_item(res));
                }
            }
            Card::new("sensitivity", "Sensitivity (\u{b1}5%)", Relevance::Info, items)
                .tag("running")
                .tag_tone(Tone::Dim)
        } else if let Some(res) = &self.result {
            items.push(DockItem::Chips {
                label: res.margin_name.clone(),
                chips: vec![Entry::new("Re-run", "", UiAction::Page(PageAct::RunSensitivity))],
            });
            if !res.bars.is_empty() {
                items.push(bars_item(res));
            } else {
                items.push(DockItem::Line {
                    text: if res.cancelled { "Sensitivity run cancelled.".into() } else { "No sensitivity bars produced.".into() },
                    tone: Tone::Dim,
                    action: None,
                    focused: false,
                    hover: None,
                });
            }
            if !res.errors.is_empty() {
                items.push(DockItem::Line {
                    text: format!("{} input(s) skipped: {}", res.errors.len(), res.errors[0]),
                    tone: Tone::Dim,
                    action: None,
                    focused: false,
                    hover: None,
                });
            }
            let c = Card::new("sensitivity", "Sensitivity (\u{b1}5%)", Relevance::Info, items);
            if self.stale {
                c.tag("stale").tag_tone(Tone::Warn)
            } else if res.cancelled {
                c.tag("partial").tag_tone(Tone::Dim)
            } else {
                c
            }
        } else {
            items.push(DockItem::Chips {
                label: "One-at-a-time \u{b1}5%".into(),
                chips: vec![Entry::new("Run sensitivity", "", UiAction::Page(PageAct::RunSensitivity))],
            });
            items.push(DockItem::Line {
                text: "Perturbs each numeric input by \u{b1}5% to rank influence on governing margin.".into(),
                tone: Tone::Dim,
                action: None,
                focused: false,
                hover: None,
            });
            Card::new("sensitivity", "Sensitivity (\u{b1}5%)", Relevance::Info, items)
        };
        card.folded = false;
        Some(card)
    }
}

fn bars_item(res: &SensitivityResult) -> DockItem {
    let max_abs = res
        .bars
        .iter()
        .map(|b| b.delta.abs())
        .fold(0.0_f64, f64::max)
        .max(1e-4);
    let rows = res
        .bars
        .iter()
        .map(|b| Bar {
            label: b.label.clone(),
            value: b.delta,
            text: format!("{:+.3} MS", b.delta),
            tone: if b.delta >= 0.0 { Tone::On } else { Tone::Warn },
            tag: b.governing.clone(),
            action: None,
        })
        .collect();
    DockItem::Bars { rows, lo: -max_abs, hi: max_abs }
}

/// Evaluate `study` with +/-5% central differences (or `ZERO_STEP` when nominal == 0), checking `cancel` between steps.
pub fn compute_study(study: &Study, cancel: &AtomicBool, done: &AtomicUsize) -> SensitivityResult {
    let baseline = study.knobs.first().and_then(|k0| (study.eval)(0, k0.value).ok().map(|(m, _)| m));
    let mut bars = Vec::new();
    let mut errors = Vec::new();
    for (i, knob) in study.knobs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bars.sort_by(|a: &SensitivityBar, b: &SensitivityBar| b.delta.abs().total_cmp(&a.delta.abs()));
            return SensitivityResult {
                margin_name: study.margin_name.clone(),
                baseline,
                bars,
                errors,
                cancelled: true,
            };
        }
        let step = if knob.value.abs() > 1e-12 { REL_STEP * knob.value.abs() } else { ZERO_STEP };
        let plus = (study.eval)(i, knob.value + step);
        if cancel.load(Ordering::Relaxed) {
            bars.sort_by(|a: &SensitivityBar, b: &SensitivityBar| b.delta.abs().total_cmp(&a.delta.abs()));
            return SensitivityResult {
                margin_name: study.margin_name.clone(),
                baseline,
                bars,
                errors,
                cancelled: true,
            };
        }
        let minus = (study.eval)(i, knob.value - step);
        match (plus, minus) {
            (Ok((mp, gp)), Ok((mm, _))) => {
                bars.push(SensitivityBar { label: knob.label.clone(), delta: 0.5 * (mp - mm), governing: gp });
            }
            (Ok((mp, gp)), Err(_)) if baseline.is_some() => {
                bars.push(SensitivityBar { label: knob.label.clone(), delta: mp - baseline.unwrap(), governing: gp });
            }
            (Err(_), Ok((mm, gm))) if baseline.is_some() => {
                bars.push(SensitivityBar { label: knob.label.clone(), delta: baseline.unwrap() - mm, governing: gm });
            }
            (Err(e), _) | (_, Err(e)) => errors.push(format!("{}: {e}", knob.label)),
        }
        done.store(i + 1, Ordering::Relaxed);
    }
    bars.sort_by(|a, b| b.delta.abs().total_cmp(&a.delta.abs()));
    SensitivityResult {
        margin_name: study.margin_name.clone(),
        baseline,
        bars,
        errors,
        cancelled: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_viewer::editor::authoring::{Authoring, Knob};
    use crate::gpu_viewer::editor::bushing::BushingSession;
    use crate::gpu_viewer::editor::preload::PreloadSession;
    use crate::page_host::bridge::Bridge;
    use serde_json::{json, Value};

    #[test]
    fn compute_study_central_difference_zero_step_and_sorting() {
        // f(x, y, z) = 2*x - 0.5*y + 10*z; at (10, 4, 0):
        // x: +/-5% -> +/-0.5 -> delta = 2*0.5 = +1.0
        // y: +/-5% -> +/-0.2 -> delta = -0.5*0.2 = -0.1
        // z: value == 0 -> ZERO_STEP=0.01 -> delta = 10*0.01 = +0.1
        let study = Study {
            margin_name: "Test margin".into(),
            knobs: vec![
                Knob { label: "x".into(), value: 10.0 },
                Knob { label: "y".into(), value: 4.0 },
                Knob { label: "z".into(), value: 0.0 },
            ],
            eval: Box::new(|i, v| {
                let mut xyz = [10.0, 4.0, 0.0];
                xyz[i] = v;
                if xyz[2] < 0.0 {
                    return Err("z must be >= 0".into());
                }
                Ok((2.0 * xyz[0] - 0.5 * xyz[1] + 10.0 * xyz[2], "mode".into()))
            }),
        };
        let cancel = AtomicBool::new(false);
        let done = AtomicUsize::new(0);
        let res = compute_study(&study, &cancel, &done);
        assert!(!res.cancelled);
        assert_eq!(done.load(Ordering::Relaxed), 3);
        assert_eq!(res.bars.len(), 3);
        // Sorted by |delta| descending: x (+1.0) is first.
        assert_eq!(res.bars[0].label, "x");
        assert!((res.bars[0].delta - 1.0).abs() < 1e-12);
        let y_bar = res.bars.iter().find(|b| b.label == "y").unwrap();
        assert!((y_bar.delta - (-0.1)).abs() < 1e-12);
        // z=0 fell back to one-sided +ZERO_STEP since z < 0 errored.
        let z_bar = res.bars.iter().find(|b| b.label == "z").unwrap();
        assert!((z_bar.delta - 0.1).abs() < 1e-12);
    }

    #[test]
    fn bushing_and_preload_study_evaluate_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let bushing = BushingSession::open(&dir.path().join("b.json")).unwrap();
        let study = bushing.study().expect("bushing study");
        assert!(!study.knobs.is_empty());
        let cancel = AtomicBool::new(false);
        let done = AtomicUsize::new(0);
        let res = compute_study(&study, &cancel, &done);
        assert!(!res.cancelled);
        assert!(!res.bars.is_empty(), "expected bushing sensitivity bars");

        let preload = PreloadSession::open(&dir.path().join("p.json")).unwrap();
        let p_study = preload.study().expect("preload study");
        assert!(!p_study.knobs.is_empty());
        let p_done = AtomicUsize::new(0);
        let p_res = compute_study(&p_study, &cancel, &p_done);
        assert!(!p_res.cancelled);
        assert!(!p_res.bars.is_empty(), "expected preload sensitivity bars");
    }

    #[test]
    fn runner_cancels_background_job() {
        let mut runner = SensitivityRunner::new(true);
        let started = Arc::new(AtomicBool::new(false));
        let started_c = Arc::clone(&started);
        let study = Study {
            margin_name: "Slow".into(),
            knobs: (0..20).map(|i| Knob { label: format!("k{i}"), value: 1.0 }).collect(),
            eval: Box::new(move |_, v| {
                started_c.store(true, Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_millis(10));
                Ok((v, "m".into()))
            }),
        };
        runner.start(study, false, Vec::new());
        assert!(runner.is_running());
        while !started.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        runner.cancel();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while runner.is_running() && std::time::Instant::now() < deadline {
            runner.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!runner.is_running(), "runner should finish promptly after cancel");
        if let Some(res) = runner.result() {
            assert!(res.cancelled || res.bars.len() < 20);
        }
    }

    #[test]
    fn stale_detection_ignores_units_toggle_and_flags_input_edit() {
        let mut runner = SensitivityRunner::new(true);
        let card_us = Card::new(
            "geom",
            "Geometry",
            Relevance::Primary,
            vec![DockItem::Field { label: "Bore".into(), value: "0.5000 in".into(), tone: Tone::Dim, action: None, focused: false }],
        );
        let card_si = Card::new(
            "geom",
            "Geometry",
            Relevance::Primary,
            vec![DockItem::Field { label: "Bore".into(), value: "12.700 mm".into(), tone: Tone::Dim, action: None, focused: false }],
        );
        let card_edited = Card::new(
            "geom",
            "Geometry",
            Relevance::Primary,
            vec![DockItem::Field { label: "Bore".into(), value: "0.6250 in".into(), tone: Tone::Dim, action: None, focused: false }],
        );
        let study = Study {
            margin_name: "M".into(),
            knobs: vec![Knob { label: "Bore".into(), value: 0.5 }],
            eval: Box::new(|_, v| Ok((v, "m".into()))),
        };
        runner.start(study, false, vec![card_us.clone()]);
        while !runner.poll() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!runner.is_stale());
        runner.check_stale(false, std::slice::from_ref(&card_us));
        assert!(!runner.is_stale());
        // Toggling SI updates the baseline display copy without marking stale.
        runner.check_stale(true, std::slice::from_ref(&card_si));
        assert!(!runner.is_stale());
        // Switching back to US with original inputs is still fresh.
        runner.check_stale(false, std::slice::from_ref(&card_us));
        assert!(!runner.is_stale());
        // Changing an input value marks stale.
        runner.check_stale(false, &[card_edited]);
        assert!(runner.is_stale());
    }

    #[test]
    fn bridge_runs_sensitivity_and_marks_stale_on_edit() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bridge::new(BushingSession::open(&dir.path().join("sens.json")).unwrap());
        b.reset();
        let s0 = b.tick().into_iter().find(|m| m["t"] == "snap").expect("snap");
        let sens_card = s0["results"].as_array().unwrap().iter().find(|c| c["id"] == "sensitivity").expect("sensitivity card");
        let run_act = sens_card["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|it| it["k"] == "chips")
            .and_then(|it| it["chips"].as_array())
            .and_then(|ch| ch.iter().find(|c| c["label"] == "Run sensitivity"))
            .and_then(|c| c["action"].as_u64())
            .expect("Run sensitivity chip");

        b.handle(&json!({"op": "act", "g": s0["g"], "i": run_act}));
        let mut s_done: Option<Value> = None;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if let Some(s) = b.tick().into_iter().find(|m| m["t"] == "snap") {
                let card = s["results"].as_array().unwrap().iter().find(|c| c["id"] == "sensitivity").unwrap();
                if card["items"].as_array().unwrap().iter().any(|it| it["k"] == "bars") {
                    s_done = Some(s);
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let s1 = s_done.expect("sensitivity bars should appear");
        let bore_field = s1["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["items"].as_array().unwrap())
            .find(|it| it["k"] == "field" && it["label"] == "Bore Diameter")
            .expect("Bore Diameter field")
            .clone();
        b.handle(&json!({"op": "field", "g": s1["g"], "i": bore_field["action"], "text": "0.625"}));
        let s2 = b.tick().into_iter().find(|m| m["t"] == "snap").expect("snap after edit");
        let card2 = s2["results"].as_array().unwrap().iter().find(|c| c["id"] == "sensitivity").unwrap();
        assert_eq!(card2["tag"], "stale");
    }

    #[test]
    fn vessel_study_ranks_wall_thickness_and_pressure() {
        let dir = tempfile::tempdir().unwrap();
        let session = crate::gpu_viewer::editor::vessel::VesselSession::open(&dir.path().join("sens-vessel.json")).unwrap();
        let study = session.study().expect("VesselSession::study should be Some");
        let cancel = AtomicBool::new(false);
        let done = AtomicUsize::new(0);
        let res = compute_study(&study, &cancel, &done);
        assert!(!res.cancelled);
        assert!(!res.bars.is_empty(), "expected non-empty sensitivity bars for Pressure Vessel");
        assert!(res.bars.iter().all(|b| b.delta.is_finite()), "all sensitivity deltas must be finite");
        assert!(res.bars.iter().take(3).any(|b| b.label.contains("Wall") || b.label.contains("Pressure") || b.label.contains("Diameter")), "expected physical shell parameters among top sensitivity bars: {:?}", res.bars);
    }
}
