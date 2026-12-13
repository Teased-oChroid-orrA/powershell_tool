//! Which web view runtime a window uses, and the one options file that remembers a chosen folder. The same for every
//! HTML workbench window: Windows uses WebView2 (the installed runtime, or a Fixed Version folder beside the program or
//! chosen by the person); macOS the system WebKit. No window code here, so it is tested everywhere.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const RUNTIME_PREFIX: &str = "Microsoft.WebView2.FixedVersionRuntime.";
const RUNTIME_EXE: &str = "msedgewebview2.exe";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Options {
    /// A Fixed Version WebView2 runtime folder chosen by the person (Taper Surface's Options dialog, or the window
    /// that could not start).
    pub webview_folder: Option<PathBuf>,
}

/// The folder holding `msedgewebview2.exe` at or one level inside `folder`, if WebView2 may run from there.
pub fn runtime_folder(folder: &Path) -> Result<PathBuf, String> {
    let text = folder.to_string_lossy().replace('/', "\\").to_lowercase();
    if text.starts_with("\\\\") && !text.starts_with("\\\\?\\") {
        return Err("WebView2 cannot run from a network (UNC) folder. Copy it to a local disk.".into());
    }
    if text.contains("\\edge\\application") {
        return Err("The folder of the Edge browser cannot be used as a WebView2 runtime.".into());
    }
    if folder.join(RUNTIME_EXE).is_file() {
        return Ok(folder.to_path_buf());
    }
    // An archive often unpacks into a folder of the same name inside the chosen one.
    let inner: Vec<PathBuf> = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?.flatten().map(|e| e.path()).filter(|p| p.join(RUNTIME_EXE).is_file()).collect();
    match inner.as_slice() {
        [only] => Ok(only.clone()),
        _ => Err(format!("{} does not hold {RUNTIME_EXE}.", folder.display())),
    }
}

/// Version numbers in a runtime folder name, for picking the newest.
fn version(name: &str) -> Vec<u32> {
    name.trim_start_matches(RUNTIME_PREFIX).split('.').map_while(|p| p.parse().ok()).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Runtime {
    /// A Fixed Version folder.
    Folder(PathBuf),
    /// The runtime installed in Windows.
    Installed,
}

/// The chosen folder, else the newest Fixed Version folder beside the program, else the installed runtime; with a
/// sentence when the chosen folder cannot be used.
pub fn choose_runtime(chosen: Option<&Path>, beside: &Path) -> (Runtime, Option<String>) {
    let mut problem = None;
    if let Some(folder) = chosen {
        match runtime_folder(folder) {
            Ok(f) => return (Runtime::Folder(f), None),
            Err(e) => problem = Some(format!("The chosen folder is not used: {e}")),
        }
    }
    let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(beside)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with(RUNTIME_PREFIX) {
                return None;
            }
            runtime_folder(&e.path()).ok().map(|f| (version(&name), f))
        })
        .collect();
    found.sort();
    (found.pop().map_or(Runtime::Installed, |f| Runtime::Folder(f.1)), problem)
}

/// The access Windows 10 needs on a copied Fixed Version folder (app container SIDs).
pub fn grant_arguments(folder: &Path) -> [[String; 3]; 2] {
    ["*S-1-15-2-2", "*S-1-15-2-1"].map(|sid| [folder.to_string_lossy().into_owned(), "/grant".into(), format!("{sid}:(OI)(CI)(RX)")])
}

/// Run [`grant_arguments`]. No administrator rights are needed on a folder the person owns (one they unzipped).
pub fn grant(folder: &Path) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("This only applies to Windows.".into());
    }
    let icacls = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("icacls"), |root| Path::new(&root).join("System32").join("icacls.exe"));
    for arguments in grant_arguments(folder) {
        let done = crate::console::without_console_window(&mut std::process::Command::new(&icacls)).args(&arguments).output().map_err(|e| format!("icacls could not start: {e}"))?;
        if !done.status.success() {
            return Err(format!("icacls failed: {}", String::from_utf8_lossy(&done.stderr).trim()));
        }
    }
    Ok(())
}

/// Whether `folder` is the runtime shipped with the program. Its access is set at every start, because unzipping or
/// copying the release does not keep it; a folder the person chose elsewhere is changed only when they ask (Options).
fn shipped(folder: &Path, beside: &Path) -> bool {
    !beside.as_os_str().is_empty() && folder.starts_with(beside)
}

fn command_line(a: &[String; 3]) -> String {
    format!("icacls \"{}\" {} \"{}\"", a[0], a[1], a[2])
}

/// The options file. It lives in the Taper Surface folder (`<app data>/taper-surface/options.json`, where the first
/// window to offer the choice put it); every window reads it from there, so a runtime chosen once serves them all.
pub struct Prefs {
    pub dir: PathBuf,
}

impl Prefs {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
    /// `<app data>/taper-surface`.
    pub fn default_dir() -> PathBuf {
        crate::paths::app_data_dir().unwrap_or_else(std::env::temp_dir).join("taper-surface")
    }
    pub fn options(&self) -> Options {
        std::fs::read_to_string(self.dir.join("options.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save_options(&self, options: &Options) -> Result<(), String> {
        let text = serde_json::to_string_pretty(options).map_err(|e| e.to_string())?;
        crate::persistence::write(self.dir.join("options.json"), text).map_err(|e| format!("The option could not be saved: {e}"))
    }
    /// The Options dialog's view of the runtime. `active` is what the window started with.
    pub fn runtime_report(&self, active: &str, problem: Option<&str>, beside: &Path) -> Value {
        let options = self.options();
        let (next, why) = choose_runtime(options.webview_folder.as_deref(), beside);
        let commands: Vec<String> = match &next {
            Runtime::Folder(f) if cfg!(windows) => grant_arguments(f).iter().map(command_line).collect(),
            _ => Vec::new(),
        };
        json!({"supported": cfg!(windows), "active": active, "folder": options.webview_folder.map(|f| f.to_string_lossy().into_owned()), "problem": why.or_else(|| problem.map(str::to_string)), "commands": commands})
    }
}

/// What a window will run on, and what is wrong (the chosen folder cannot be used, or access to the shipped one could
/// not be set). On Windows this also sets that access and points the WebView2 loader at the folder (or clears it): it
/// must run before any other thread exists.
pub fn activate(prefs: &Prefs, beside: &Path) -> (String, Option<String>) {
    if !cfg!(windows) {
        return ("the system web view".to_string(), None);
    }
    let (runtime, mut problem) = choose_runtime(prefs.options().webview_folder.as_deref(), beside);
    match runtime {
        Runtime::Folder(folder) => {
            if shipped(&folder, beside) {
                // Not fatal: the folder may already have the access (Program Files passes it on) and not be writable.
                if let Err(e) = grant(&folder) {
                    let e = format!("Read access for app containers could not be set on the runtime folder ({e}). If the window stays blank, copy the program to a folder you own.");
                    problem = Some(problem.map_or(e.clone(), |p| format!("{p} {e}")));
                }
            }
            std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &folder);
            (folder.to_string_lossy().into_owned(), problem)
        }
        Runtime::Installed => {
            std::env::remove_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER");
            ("the WebView2 runtime installed in Windows".to_string(), problem)
        }
    }
}

/// The folder of the running program (where a Fixed Version runtime may sit beside it).
pub fn beside_program() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_runtime(root: &Path, relative: &str) -> PathBuf {
        let dir = root.join(relative);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(RUNTIME_EXE), b"").unwrap();
        dir
    }

    #[test]
    fn the_newest_runtime_beside_the_program_is_used_unless_a_folder_is_chosen() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(choose_runtime(None, root.path()), (Runtime::Installed, None));
        fake_runtime(root.path(), "Microsoft.WebView2.FixedVersionRuntime.99.0.1.2.x64");
        let newest = fake_runtime(root.path(), "Microsoft.WebView2.FixedVersionRuntime.158.0.4370.61.x64");
        assert_eq!(choose_runtime(None, root.path()), (Runtime::Folder(newest.clone()), None));
        let chosen = fake_runtime(root.path(), "elsewhere/inside");
        assert_eq!(choose_runtime(Some(&root.path().join("elsewhere")), root.path()), (Runtime::Folder(chosen), None), "one level in is found");
        let (runtime, problem) = choose_runtime(Some(&root.path().join("nothing")), root.path());
        assert_eq!(runtime, Runtime::Folder(newest));
        assert!(problem.unwrap().contains("not used"));
    }

    #[test]
    fn network_and_edge_folders_are_refused() {
        for bad in [r"\\server\share\runtime", r"C:\Program Files (x86)\Microsoft\Edge\Application\120.0.0.0"] {
            assert!(runtime_folder(Path::new(bad)).is_err(), "{bad}");
        }
        let [a, _] = grant_arguments(Path::new("C:\\a b"));
        assert_eq!(command_line(&a), "icacls \"C:\\a b\" /grant \"*S-1-15-2-2:(OI)(CI)(RX)\"");
    }

    #[test]
    fn only_the_runtime_beside_the_program_has_its_access_set_without_asking() {
        let beside = Path::new("app");
        assert!(shipped(&beside.join("runtime"), beside));
        assert!(!shipped(Path::new("elsewhere/runtime"), beside));
        assert!(!shipped(Path::new("elsewhere/runtime"), Path::new("")), "an unknown program folder ships nothing");
    }

    #[cfg(windows)]
    #[test]
    fn the_grant_gives_both_app_container_accounts_read_access_that_files_inherit() {
        let root = tempfile::tempdir().unwrap();
        let folder = fake_runtime(root.path(), "a runtime");
        grant(&folder).unwrap();
        grant(&folder).unwrap();
        // `/save` writes the ACLs as SDDL, which does not depend on the Windows language ("AC" is all app packages).
        let saved = root.path().join("acl.txt");
        let done = std::process::Command::new("icacls").arg(folder.join(RUNTIME_EXE)).arg("/save").arg(&saved).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let bytes = std::fs::read(saved).unwrap();
        let sddl = String::from_utf16_lossy(&bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        assert!(sddl.contains(";;;AC)") && sddl.contains(";;;S-1-15-2-2)"), "{sddl}");
    }

    #[test]
    fn options_round_trip() {
        let root = tempfile::tempdir().unwrap();
        let prefs = Prefs::new(root.path().to_path_buf());
        assert_eq!(prefs.options(), Options::default());
        let chosen = Options { webview_folder: Some(root.path().join("wv")) };
        prefs.save_options(&chosen).unwrap();
        assert_eq!(prefs.options(), chosen);
    }

    #[test]
    fn the_report_names_what_runs_and_why_a_chosen_folder_is_not_used() {
        let root = tempfile::tempdir().unwrap();
        let prefs = Prefs::new(root.path().to_path_buf());
        prefs.save_options(&Options { webview_folder: Some(root.path().join("nope")) }).unwrap();
        let r = prefs.runtime_report("the system web view", None, root.path());
        assert_eq!(r["active"], "the system web view");
        assert!(r["problem"].as_str().unwrap().contains("not used"));
        assert_eq!(r["supported"], cfg!(windows));
    }

    #[test]
    fn a_window_on_this_machine_reports_its_runtime() {
        let root = tempfile::tempdir().unwrap();
        let (active, problem) = activate(&Prefs::new(root.path().to_path_buf()), root.path());
        assert!(!active.is_empty());
        assert!(problem.is_none(), "nothing was chosen, so nothing can be wrong with it");
    }
}
