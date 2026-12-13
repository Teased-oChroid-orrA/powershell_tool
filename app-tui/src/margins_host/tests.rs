use super::bridge::Bridge;
use super::report;
use super::scan::Found;
use super::session::Session;
use crate::gpu_viewer::editor::rollup::{Kind, Verdict};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn samples() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    super::write_samples(&path).unwrap();
    (dir, path)
}

fn settle(s: &mut Session) {
    let started = Instant::now();
    while s.running() {
        assert!(started.elapsed() < Duration::from_secs(300), "the batch never finished");
        s.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn row<'a>(s: &'a Session, name: &str) -> &'a super::session::Row {
    s.rows.iter().find(|r| r.file_name() == name).unwrap_or_else(|| panic!("{name} is not listed"))
}

/// Every byte of every file under `dir`.
fn contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).map(|p| (p.clone(), std::fs::read(p).unwrap())).collect();
    v.sort();
    v
}

#[test]
fn a_folder_lists_its_cases_worst_first_and_writes_nothing() {
    let (_keep, dir) = samples();
    let before = contents(&dir);
    let mut s = Session::default();
    s.add_folder(&dir);
    settle(&mut s);
    assert_eq!(s.rows.len(), 4);
    assert_eq!(s.skipped.len(), 1);
    assert_eq!(row(&s, "tank.json").verdict(), Some(Verdict::Fail));
    assert_eq!(row(&s, "broken.json").verdict(), Some(Verdict::Unreadable));
    let order: Vec<Verdict> = s.sorted().iter().map(|r| r.verdict().unwrap()).collect();
    let mut expected = order.clone();
    expected.sort();
    assert_eq!(order, expected);
    assert_eq!(order[0], Verdict::Fail);
    s.rerun_all();
    settle(&mut s);
    assert_eq!(contents(&dir), before, "case files are only read");
}

#[test]
fn a_picked_file_that_is_not_a_case_is_listed_with_the_reason() {
    let (_keep, dir) = samples();
    let mut s = Session::default();
    s.add_file(&dir.join("notes.json"));
    s.add_file(&dir.join("absent.json"));
    assert!(!s.running());
    assert_eq!(s.rows.len(), 2);
    assert!(s.rows.iter().all(|r| r.verdict() == Some(Verdict::Unreadable) && r.kind.is_none()));
}

#[test]
fn sidecar_and_hidden_files_are_not_cases() {
    let (_keep, dir) = samples();
    std::fs::copy(dir.join("tank.json"), dir.join("tank.recovery.json")).unwrap();
    std::fs::copy(dir.join("tank.json"), dir.join(".tank.json")).unwrap();
    std::fs::create_dir(dir.join("sub")).unwrap();
    std::fs::copy(dir.join("tank.json"), dir.join("sub/deep.json")).unwrap();
    let mut found = Found::default();
    found.add_folder(&dir);
    let names: Vec<String> = found.cases.iter().map(|(p, _)| p.strip_prefix(&dir).unwrap().display().to_string()).collect();
    assert_eq!(found.cases.len(), 5, "{names:?}");
    assert!(found.cases.iter().any(|(p, k)| p.ends_with("deep.json") && *k == Ok(Kind::Vessel)));
}

#[test]
fn a_changed_case_is_flagged_and_run_again() {
    let (_keep, dir) = samples();
    let mut s = Session::default();
    s.add_file(&dir.join("tank.json"));
    settle(&mut s);
    assert!(row(&s, "tank.json").flags.is_empty());
    let file = std::fs::File::options().write(true).open(dir.join("tank.json")).unwrap();
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
    s.look(true);
    assert!(row(&s, "tank.json").flags.iter().any(|f| f == "changed since this run"), "{:?}", row(&s, "tank.json").flags);
    assert_eq!(s.snapshot()["changed"], 1);
    s.rerun_changed();
    settle(&mut s);
    assert!(!row(&s, "tank.json").flags.iter().any(|f| f == "changed since this run"));
}

#[test]
fn cancel_leaves_no_row_waiting_and_remove_takes_a_row_out() {
    let (_keep, dir) = samples();
    let mut s = Session::default();
    s.add_folder(&dir);
    s.cancel();
    assert!(!s.running());
    assert!(s.rows.iter().all(|r| !r.queued));
    let id = s.rows[0].id;
    s.remove(id);
    assert_eq!(s.rows.len(), 3);
    s.rerun_changed();
    settle(&mut s);
    assert!(s.rows.iter().all(|r| r.result.is_some()));
    s.clear();
    assert!(s.rows.is_empty() && s.sources.is_empty() && s.skipped.is_empty());
}

#[test]
fn the_report_and_csv_hold_every_case_and_never_replace_a_case_file() {
    let (_keep, dir) = samples();
    let mut s = Session::default();
    s.add_folder(&dir);
    settle(&mut s);
    let html = report::html(&s);
    let csv = report::csv(&s);
    for r in &s.rows {
        assert!(html.contains(&r.file_name()), "{}", r.file_name());
        assert!(csv.contains(&r.file_name()), "{}", r.file_name());
    }
    assert!(html.contains("Tank shell"));
    let case = dir.join("tank.json");
    let before = std::fs::read(&case).unwrap();
    assert!(report::write(&case, &html).is_err());
    assert_eq!(std::fs::read(&case).unwrap(), before);
    report::write(&dir.join("out.html"), &html).unwrap();
}

#[test]
fn text_from_a_case_is_escaped_in_both_exports() {
    let (_keep, dir) = samples();
    let text = std::fs::read_to_string(dir.join("tank.json")).unwrap().replace("Tank shell", "=cmd<script>,x");
    std::fs::write(dir.join("tank.json"), text).unwrap();
    let mut s = Session::default();
    s.add_file(&dir.join("tank.json"));
    settle(&mut s);
    assert!(!report::html(&s).contains("<script>"));
    assert!(report::csv(&s).contains("\"'=cmd<script>,x\""), "{}", report::csv(&s));
}

#[test]
fn the_bridge_sends_the_list_once_until_it_changes() {
    let (_keep, dir) = samples();
    let mut b = Bridge::new(Session::default());
    assert_eq!(b.tick().len(), 1);
    assert!(b.tick().is_empty());
    b.handle(&json!({"op": "ready"}));
    assert_eq!(b.tick()[0]["t"], "snap");
    b.session.add_folder(&dir);
    settle(&mut b.session);
    let snap = b.tick().remove(0);
    assert_eq!(snap["rows"].as_array().unwrap().len(), 4);
    assert_eq!(snap["rows"][0]["verdict"], "FAIL");
    assert!(snap["run"].is_null());
}

#[test]
fn the_page_passes_the_kit_checks() {
    crate::html_kit::assets::check_page(super::ui::asset, "Margin Summary");
}
