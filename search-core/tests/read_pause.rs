//! `orchestrator::set_read_pause_ms` keeps a file visibly "in flight".
//!
//! The pause is a process-wide static, so this lives in its own integration
//! test binary: no other test can observe the slowed reads.

use search_core::models::SearchSettings;
use search_core::orchestrator;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn read_pause_keeps_a_file_in_flight_in_progress_reports() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "needle in a haystack\n").unwrap();
    let settings = SearchSettings {
        search_path: dir.path().to_string_lossy().into_owned(),
        output_folder: dir.path().to_string_lossy().into_owned(),
        filters: vec!["needle".into()],
        ..Default::default()
    };

    orchestrator::set_read_pause_ms(600);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let result = orchestrator::run(settings, Some(tx), CancellationToken::new()).await;
    orchestrator::set_read_pause_ms(0);

    result.expect("search should finish");
    let mut listed = false;
    while let Ok(report) = rx.try_recv() {
        listed |= report.in_flight_files.iter().any(|f| f.file_name == "a.txt");
    }
    assert!(listed, "a.txt was never listed in a progress report's in_flight_files");
}
