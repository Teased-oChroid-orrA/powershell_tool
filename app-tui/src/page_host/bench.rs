//! Timings of the page bridge per workbench, for before/after comparison when the shared layer changes:
//! `cargo test --release -p app-tui --lib page_host::bench -- --ignored --nocapture`.

use super::bridge::Bridge;
use crate::gpu_viewer::editor::authoring::Authoring;
use crate::gpu_viewer::editor::{bushing::BushingSession, eccentric::EccentricSession, lug::LugSession, preload::PreloadSession};
use serde_json::{json, Value};
use std::time::Instant;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The first snapshot, its size, the median idle tick and the median typed-value-to-snapshot time.
fn measure<S: Authoring>(name: &str, session: S) {
    let mut b = Bridge::new(session);
    let t = Instant::now();
    let first = b.tick();
    let first_ms = ms(t);
    let snap = first.iter().find(|m| m["t"] == "snap").expect("a snapshot").clone();
    let bytes = snap.to_string().len();
    let field = snap["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| c["items"].as_array().into_iter().flatten())
        .find(|i| i["kind"] == "number")
        .expect("a number input")
        .clone();
    let idle = median((0..50).map(|_| {
        let t = Instant::now();
        b.tick();
        ms(t)
    }).collect());
    // The same field, two values alternating, so every round changes the model and the snapshot.
    let shown: String = field["value"].as_str().unwrap_or_default().chars().take_while(|c| !c.is_whitespace()).collect();
    let base: f64 = shown.trim_start_matches('+').parse().unwrap_or(1.0);
    let label = field["label"].clone();
    let mut now = snap;
    let edit = median((0..20).map(|k| {
        let value = base * if k % 2 == 0 { 1.01 } else { 1.0 };
        let action = now["inputs"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|c| c["items"].as_array().into_iter().flatten())
            .find(|i| i["label"] == label)
            .map(|i| i["action"].clone())
            .expect("the field");
        let t = Instant::now();
        b.handle(&json!({"op": "field", "g": now["g"], "i": action, "text": format!("{value}")}));
        let out: Vec<Value> = b.tick();
        let took = ms(t);
        if let Some(s) = out.into_iter().find(|m| m["t"] == "snap") {
            now = s;
        }
        took
    }).collect());
    println!("BENCH {name}: first {first_ms:.2} ms, snapshot {bytes} bytes, idle tick {idle:.3} ms, edit to snapshot {edit:.3} ms ({label})");
}

#[test]
#[ignore = "a timing report, run by hand in release"]
fn page_bridge_timings() {
    let dir = tempfile::tempdir().unwrap();
    let at = |n: &str| dir.path().join(n);
    measure("bushing", BushingSession::open(&at("bushing.json")).unwrap());
    measure("eccentric", EccentricSession::open(&at("eccentric.json")).unwrap());
    measure("lug", LugSession::open(&at("lug.json")).unwrap());
    measure("preload", PreloadSession::open(&at("preload.json")).unwrap());
}
