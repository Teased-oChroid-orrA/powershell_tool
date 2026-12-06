//! What a model file keeps beside the problem (#44): the probe, the cut and the plotted lines, as an extra `view` key that
//! `Problem::from_json` passes over, so files without it load unchanged; and the load-case results, in `<model file>.cases`
//! (`fea_problem::case_store`), so a reopened model need not be solved again.
use super::multi::{Places, VIEW_VERSION};
use super::*;
use fea_problem::case_store;

#[derive(serde::Serialize)]
struct ModelFile<'a> {
    #[serde(flatten)]
    problem: &'a Problem,
    view: Places,
}

/// Where the load-case results of the model file `model` are kept.
pub(super) fn results_path(model: &std::path::Path) -> PathBuf {
    let mut name = model.as_os_str().to_owned();
    name.push(".cases");
    PathBuf::from(name)
}

fn read_results(path: &std::path::Path, problem: &Problem) -> Result<fea_problem::case_set::CaseSet, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > case_store::MAX_BYTES as u64 {
        return Err("the file is larger than a saved result set may be".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let import = match &problem.geometry {
        Geometry::Imported { path, .. } => std::fs::read_to_string(path).ok(),
        _ => None,
    };
    case_store::decode(&text, problem, import.as_deref())
}

impl SolidSession {
    /// The model file's text: the problem, and the `view` key when there is anything in it.
    pub(super) fn model_json(&self) -> Result<String, String> {
        let view = self.mc.places();
        if view.is_empty() {
            return self.problem.to_json();
        }
        serde_json::to_string_pretty(&ModelFile { problem: &self.problem, view }).map_err(|e| e.to_string())
    }

    /// Write the load-case results beside the saved model when they are those of the model; what to add to the status line.
    pub(super) fn save_results(&self) -> Option<String> {
        let set = self.multi_current()?;
        let path = results_path(&self.path);
        Some(match case_store::encode(set).and_then(|text| crate::persistence::write_derived(&path, text).map_err(|e| e.to_string())) {
            Ok(()) => "load-case results saved with it".into(),
            Err(why) => format!("the load-case results were not saved: {why}"),
        })
    }

    /// After the model in the file at `self.path` became the session's model: its view, and its saved load-case results when
    /// they belong to it. Returns what the status line should add.
    pub(super) fn restore_saved(&mut self) -> Option<String> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        // Only the file of this very model: a model derived from elsewhere may be about to overwrite an older file.
        let mut stored = Problem::from_json(&text).ok()?;
        let _ = stored.apply_history();
        if stored != self.problem {
            return None;
        }
        let mut notes = Vec::new();
        let results = results_path(&self.path);
        if results.exists() {
            match read_results(&results, &self.problem) {
                Ok(set) => {
                    self.take_case_set(set);
                    notes.push("load-case results restored".to_string());
                }
                Err(why) => notes.push(format!("saved load-case results not used: {why}")),
            }
        }
        notes.extend(self.restore_view(&text));
        self.touch();
        (!notes.is_empty()).then(|| notes.join("; "))
    }

    /// Put back the `view` key of the model text `text`; why it could not be, when it could not.
    pub(super) fn restore_view(&mut self, text: &str) -> Option<String> {
        let view = serde_json::from_str::<serde_json::Value>(text).ok()?.get_mut("view")?.take();
        match serde_json::from_value::<Places>(view) {
            Ok(places) if places.version <= VIEW_VERSION => {
                let mesh = self.multi_current().and_then(|s| s.mesh()).map(case_store::mesh_fingerprint);
                self.mc.restore_places(places, mesh);
                None
            }
            Ok(places) => Some(format!("the saved probe and cut are of a newer version ({})", places.version)),
            Err(e) => Some(format!("the saved probe and cut are unreadable: {e}")),
        }
    }
}
