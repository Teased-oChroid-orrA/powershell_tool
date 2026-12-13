//! The user-added custom materials (the picker's "add a material" form), kept in the app data folder under a file of this
//! toolbox's own, so they are there the next run. Several windows share the file: adding merges into what is on disk.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::app_data_dir;

/// Where the custom materials are kept (`None`: no app data folder on this machine).
pub fn config_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("settings-tui-pressure-vessel.json"))
}

/// One user-added material - plain owned fields (unlike
/// `mechanics_core::materials::Material`'s `&'static str` id/name, which
/// exist for a `'static` built-in table, not a deserialized one).
/// `fbru_ksi`/`fsu_ksi` are deliberately not carried here - this toolbox
/// never reads them (see `model.rs::leak_custom_material`'s own comment).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedMaterial {
    pub name: String,
    pub e_ksi: f64,
    pub sy_ksi: f64,
    pub ftu_ksi: f64,
    pub nu: f64,
    pub alpha_u_f: f64,
}

impl From<&mechanics_core::materials::Material> for PersistedMaterial {
    fn from(m: &mechanics_core::materials::Material) -> Self {
        Self { name: m.name.to_string(), e_ksi: m.e_ksi, sy_ksi: m.sy_ksi, ftu_ksi: m.ftu_ksi, nu: m.nu, alpha_u_f: m.alpha_u_f }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedFile {
    #[serde(default)]
    materials: Vec<PersistedMaterial>,
}

/// Empty (not `Option`/`Result`) on a missing/corrupt/unwritable file -
/// "no custom materials yet" is indistinguishable from "couldn't read the
/// file" for this toolbox's purposes, and both should behave identically
/// to a fresh install: never a reason to interrupt startup.
pub fn load() -> Vec<PersistedMaterial> {
    config_path().and_then(|p| read_at(&p).ok()).unwrap_or_default()
}

/// The materials kept in `path`; none when there is no file, `Err` when the file is there but cannot be read.
pub fn read_at(path: &Path) -> Result<Vec<PersistedMaterial>, String> {
    let json = match std::fs::read_to_string(path) {
        Ok(json) => json,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    serde_json::from_str::<PersistedFile>(&json).map(|f| f.materials).map_err(|e| format!("{} is not a material library: {e}", path.display()))
}

/// Keep `material` in the library at `path`: the file is read again first, so what another window added since this one
/// started stays; a material of the same name is replaced. A file that cannot be read is left as it is.
pub fn add_at(path: &Path, material: &PersistedMaterial) -> Result<(), String> {
    let mut materials = read_at(path)?;
    match materials.iter_mut().find(|m| m.name == material.name) {
        Some(m) => *m = material.clone(),
        None => materials.push(material.clone()),
    }
    let json = serde_json::to_string_pretty(&PersistedFile { materials }).map_err(|e| e.to_string())?;
    crate::persistence::write(path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(name: &str, e_ksi: f64) -> PersistedMaterial {
        PersistedMaterial { name: name.to_string(), e_ksi, sy_ksi: 5000.0, ftu_ksi: 6000.0, nu: 0.25, alpha_u_f: 3.0 }
    }

    #[test]
    fn adding_merges_with_what_another_window_added_and_replaces_a_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings-tui-pressure-vessel.json");
        assert_eq!(read_at(&path).unwrap(), Vec::new());
        add_at(&path, &made("Mine", 1.0)).unwrap();
        // A second window, which never saw "Mine", adds its own.
        add_at(&path, &made("Theirs", 2.0)).unwrap();
        add_at(&path, &made("Mine", 3.0)).unwrap();
        assert_eq!(read_at(&path).unwrap(), vec![made("Mine", 3.0), made("Theirs", 2.0)]);
    }

    #[test]
    fn an_unreadable_library_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "not json").unwrap();
        assert!(add_at(&path, &made("Mine", 1.0)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(read_at(&path).unwrap(), Vec::new());
    }
}
