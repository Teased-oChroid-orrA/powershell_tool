//! The Margin Summary workbench (`--gpu-margins-html`): pick case files or folders, run each again with its own
//! workbench's solver (`gpu_viewer::editor::rollup`) and list them worst first, with a printable report and a CSV.
//! Case files are only read. `scan`, `session`, `report` and `bridge` have no window and are tested everywhere.

pub mod bridge;
pub mod report;
pub mod scan;
pub mod session;
pub mod ui;

#[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
mod window;

use std::path::Path;

pub use crate::html_kit::Launch;

/// Open the window (`--gpu-margins-html [file or folder]`, or `--selftest [report]`).
pub fn run(path: &Path) -> Result<(), String> {
    #[cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))]
    {
        window::run(Launch::from_process(path))
    }
    #[cfg(not(all(feature = "gpu-viewer", any(windows, target_os = "macos"))))]
    {
        let _ = path;
        Err("the Margin Summary window needs Windows (WebView2) or macOS".into())
    }
}

/// A few cases for the self test: one that fails, some that pass and one file that cannot be evaluated.
pub(crate) fn write_samples(dir: &Path) -> Result<(), String> {
    use crate::gpu_viewer::editor::{bushing, fastener, vessel};
    use crate::toolboxes::{bushing::model::BushingModel, fastener_hole::model::FastenerHoleModel, pressure_vessel::model::PressureVesselModel};
    let burst = PressureVesselModel { internal_pressure: 1.0e5, ..Default::default() };
    let files = [
        ("bushing.json", bushing::file::BushingFile::capture(&BushingModel::default(), "Flap hinge").to_json()),
        ("holes.json", fastener::file::FastenerFile::capture(&FastenerHoleModel::default(), "Wing skin").to_json()),
        ("tank.json", vessel::file::VesselFile::capture(&burst, "Tank shell").to_json()),
        ("broken.json", "{ \"dimensions\": ".to_string()),
        ("notes.json", "{ \"hello\": 1 }".to_string()),
    ];
    for (name, text) in files {
        std::fs::write(dir.join(name), text).map_err(|e| format!("cannot write {name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
