//! Which files of a picked file or folder are case files.

use crate::gpu_viewer::editor::rollup::Kind;
use std::path::{Path, PathBuf};

/// Most case files one list holds.
pub const CASE_LIMIT: usize = 500;
/// Folders deeper than this under a picked folder are not entered.
const DEPTH: usize = 6;
/// A case file larger than this is not read.
const SIZE_LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Found {
    /// The kind, or why the file cannot be read (listed, so a picked case never goes missing without a word).
    pub cases: Vec<(PathBuf, Result<Kind, String>)>,
    /// JSON files in a folder that no workbench wrote.
    pub skipped: Vec<PathBuf>,
    /// What was left out of the walk.
    pub notes: Vec<String>,
}

/// Read a case file's text (bounded).
pub fn read(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read it: {e}"))?;
    if !meta.is_file() {
        return Err("not a file".into());
    }
    if meta.len() > SIZE_LIMIT {
        return Err(format!("larger than {} MB, so it was not read", SIZE_LIMIT / 1024 / 1024));
    }
    std::fs::read_to_string(path).map_err(|e| format!("cannot read it: {e}"))
}

/// The file beside a case that a workbench writes and that is not a case of its own.
fn sidecar(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        let n = n.to_ascii_lowercase();
        n.ends_with(".recovery.json") || n.ends_with(".fe.json")
    })
}

fn is_json(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

impl Found {
    /// A file the person picked: an error row when it is not a case, never a silent skip.
    pub fn add_file(&mut self, path: &Path) {
        let kind = match read(path).and_then(|t| Kind::detect(&t)) {
            Ok(Some(k)) => Ok(k),
            Ok(None) => Err("not a case file of any workbench".to_string()),
            Err(why) => Err(why),
        };
        self.push(path.to_path_buf(), kind);
    }

    fn push(&mut self, path: PathBuf, kind: Result<Kind, String>) {
        if self.cases.iter().any(|(p, _)| *p == path) {
            return;
        }
        if self.cases.len() >= CASE_LIMIT {
            let note = format!("Only the first {CASE_LIMIT} case files are listed.");
            if !self.notes.contains(&note) {
                self.notes.push(note);
            }
            return;
        }
        self.cases.push((path, kind));
    }

    /// Every case file under `folder`. Hidden entries and linked folders are not entered.
    pub fn add_folder(&mut self, folder: &Path) {
        self.walk(folder, 0);
    }

    fn walk(&mut self, folder: &Path, depth: usize) {
        let entries = match std::fs::read_dir(folder) {
            Ok(e) => e,
            Err(e) => {
                self.notes.push(format!("{} could not be listed: {e}", folder.display()));
                return;
            }
        };
        let mut paths: Vec<_> = entries.filter_map(Result::ok).filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| (e.path(), e.file_type())).collect();
        paths.sort_by(|a, b| a.0.cmp(&b.0));
        for (path, kind) in paths {
            if kind.is_ok_and(|k| k.is_dir()) {
                if depth < DEPTH {
                    self.walk(&path, depth + 1);
                } else {
                    self.notes.push(format!("{} is too deep and was not entered.", path.display()));
                }
            } else if is_json(&path) && !sidecar(&path) {
                match read(&path).and_then(|t| Kind::detect(&t)) {
                    Ok(Some(k)) => self.push(path, Ok(k)),
                    Ok(None) => self.skipped.push(path),
                    Err(why) => self.push(path, Err(why)),
                }
            }
        }
    }
}
