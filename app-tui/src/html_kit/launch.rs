//! How an HTML workbench window was started: `--gpu-<name>-html [target]` or `--selftest [report]`.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub struct Launch {
    /// What to open: the Taper project file, the Search folder, the Bushing case. `None`: the window's own default
    /// (the last session, the saved folder, `bushing-case.json`).
    pub target: Option<PathBuf>,
    /// `Some`: self test, writing its report here when given.
    pub selftest: Option<Option<PathBuf>>,
}

impl Launch {
    /// `path` is the first argument after the flag (`--selftest` or the target, empty for none), `rest` the ones after it.
    /// A target written before `--selftest` is dropped, because a self test never opens the person's files. Ignoring
    /// `--selftest` there instead would open a normal window and leave a script waiting for a report that never comes.
    pub fn from_args(path: &Path, rest: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut rest = rest.into_iter();
        let mut next = rest.next();
        let mut selftest = path.as_os_str() == "--selftest";
        if !selftest && next.as_deref() == Some(Path::new("--selftest")) {
            selftest = true;
            next = rest.next();
        }
        if selftest {
            Self { target: None, selftest: Some(next) }
        } else {
            Self { target: (!path.as_os_str().is_empty()).then(|| path.to_path_buf()), selftest: None }
        }
    }

    /// The arguments of this process: `<exe> <flag> [target] [--selftest [report]]`.
    pub fn from_process(path: &Path) -> Self {
        Self::from_args(path, std::env::args_os().skip(3).map(PathBuf::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selftest_and_target_arguments_are_recognised() {
        assert_eq!(Launch::from_args(Path::new("--selftest"), Some("r.txt".into())).selftest, Some(Some("r.txt".into())));
        assert_eq!(Launch::from_args(Path::new("--selftest"), None).selftest, Some(None));
        assert_eq!(Launch::from_args(Path::new(""), None), Launch { target: None, selftest: None });
        assert_eq!(Launch::from_args(Path::new("a.json"), None).target, Some("a.json".into()));
        let after_target = Launch::from_args(Path::new("a.json"), ["--selftest".into(), "r.txt".into()]);
        assert_eq!(after_target, Launch { target: None, selftest: Some(Some("r.txt".into())) });
    }
}
