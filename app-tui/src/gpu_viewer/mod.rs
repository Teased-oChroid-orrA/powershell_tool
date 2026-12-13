//! Direct wgpu companion viewport. Scene construction is pure; process/window I/O belongs to runners.
pub mod bench;
pub mod controller;
pub mod dashboard;
pub mod display;
pub mod editor;
#[cfg(feature = "gpu-viewer")]
pub mod gui;
pub mod menu;
pub mod menus;
pub mod nav;
pub mod page;
pub mod progress;
pub mod results;
#[cfg(feature = "gpu-viewer")]
pub mod render;
pub mod scene;
pub mod sketch;
pub mod text;
pub mod transient;
pub mod transport;
pub mod ui;
#[cfg(feature = "gpu-viewer")]
pub mod window;
pub use scene::Scene;

pub fn run(path: &std::path::Path) -> Result<(), String> {
    #[cfg(feature = "gpu-viewer")]
    {
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 256 * 1024 * 1024 {
            return Err("GPU scene exceeds the 256 MiB file budget".into());
        }
        let project =
            transport::read_project(std::fs::File::open(path).map_err(|e| e.to_string())?)?;
        window::run(project)
    }
    #[cfg(not(feature = "gpu-viewer"))]
    {
        let _ = path;
        Err("rebuild with the gpu-viewer feature to open a native viewport".into())
    }
}

/// Which model the native editor window edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorKind {
    /// Frame / truss members (`fea_problem::members`).
    Members,
    /// A meshed solid (`fea_problem::Problem`, the Workbench's file format).
    Solid,
    /// The bushing press-fit workbench (`editor::bushing::file::BushingFile`).
    Bushing,
    BushingStackup,
    /// The eccentric-bushing spin-capacity workbench (`editor::eccentric::file::EccentricFile`).
    Eccentric,
    /// The Fastener Hole workbench (`editor::fastener::file::FastenerFile`).
    FastenerHole,
    /// The Plate Edge workbench (`editor::plate_edge::inputs::PlateEdgeInputs`).
    PlateEdge,
    Thread,
    /// The Assembly Joints window (`editor::assembly`); its argument is an optional STEP assembly, it writes nothing.
    Assembly,
    /// The Search workbench: an HTML page in a window of its own (`crate::search_host`, never a dashboard tab) over
    /// `editor::search`; its argument is an optional folder to search, its settings are the Search toolbox's own
    /// (`settings-tui.json`).
    Search,
    /// The Material Lookup workbench: an HTML page in a window of its own (`crate::materials_host`, never a dashboard tab); it has no file.
    Materials,
    /// The Margin Summary (`crate::margins_host`): every case file's verdict in one list, an HTML window of its own.
    Margins,
    /// The Pressure Vessel workbench (`editor::vessel::file::VesselFile`).
    PressureVessel,
    /// The Preload Analysis workbench (`editor::preload::file::PreloadFile`).
    Preload,
    /// The Lug Analysis workbench (`editor::lug::file::LugFile`).
    Lug,
    /// The Taper Surface workbench (`crate::taper_host`): an HTML page in a window of its own, never a dashboard tab.
    Taper,
}
impl EditorKind {
    /// Command-line flag of the editor process.
    pub fn flag(self) -> &'static str {
        match self {
            EditorKind::Members => "--gpu-editor",
            EditorKind::Solid => "--gpu-solid",
            EditorKind::Bushing => "--gpu-bushing-html",
            EditorKind::BushingStackup => "--gpu-bushing-stackup",
            EditorKind::Eccentric => "--gpu-eccentric-html",
            EditorKind::FastenerHole => "--gpu-fastener",
            EditorKind::PlateEdge => "--gpu-plate-edge",
            EditorKind::Thread => "--gpu-thread",
            EditorKind::Assembly => "--gpu-assembly",
            EditorKind::Search => "--gpu-search-html",
            EditorKind::Materials => "--gpu-materials-html",
            EditorKind::Margins => "--gpu-margins-html",
            EditorKind::PressureVessel => "--gpu-pressure-vessel-html",
            EditorKind::Preload => "--gpu-preload-html",
            EditorKind::Lug => "--gpu-lug-html",
            EditorKind::Taper => "--gpu-taper",
        }
    }
    /// Whether the workbench is an HTML window in a process of its own (never a dashboard tab): Taper Surface, Search, Bushing, Eccentric Bushing,
    /// Pressure Vessel, Preload Analysis, Lug Analysis, Material Lookup and Margin Summary.
    pub fn own_window(self) -> bool {
        matches!(self, EditorKind::Taper | EditorKind::Search | EditorKind::Bushing | EditorKind::Eccentric | EditorKind::PressureVessel | EditorKind::Preload | EditorKind::Lug | EditorKind::Materials | EditorKind::Margins)
    }
    pub fn from_flag(flag: &str) -> Option<Self> {
        [EditorKind::Members, EditorKind::Solid, EditorKind::Bushing, EditorKind::BushingStackup, EditorKind::Eccentric, EditorKind::FastenerHole, EditorKind::PlateEdge, EditorKind::Thread, EditorKind::Assembly, EditorKind::Search, EditorKind::Materials, EditorKind::Margins, EditorKind::PressureVessel, EditorKind::Preload, EditorKind::Lug, EditorKind::Taper].into_iter().find(|k| k.flag() == flag)
    }
    pub fn title(self) -> &'static str {
        match self {
            EditorKind::Members => "Member editor",
            EditorKind::Solid => "Solid editor",
            EditorKind::Bushing => "Bushing workbench",
            EditorKind::BushingStackup => "Hole Perpendicularity & Alignment",
            EditorKind::Eccentric => "Eccentric bushing workbench",
            EditorKind::FastenerHole => "Fastener hole workbench",
            EditorKind::PlateEdge => "Plate edge workbench",
            EditorKind::Thread => "Thread workbench",
            EditorKind::Assembly => "Assembly joints workbench",
            EditorKind::Search => "Search workbench",
            EditorKind::Materials => "Material Lookup",
            EditorKind::Margins => "Margin Summary",
            EditorKind::PressureVessel => "Pressure vessel workbench",
            EditorKind::Preload => "Preload analysis workbench",
            EditorKind::Lug => "Lug analysis workbench",
            EditorKind::Taper => "Taper surface workbench",
        }
    }
    /// File used when none is given (Search: none, the saved folder is kept; Material Lookup has no file).
    pub fn default_file(self) -> &'static str {
        match self {
            EditorKind::Members => "member-model.json",
            EditorKind::Solid => "solid-model.json",
            EditorKind::Bushing => "bushing-case.json",
            EditorKind::BushingStackup => "bushing-stackup.json",
            EditorKind::Eccentric => "eccentric-case.json",
            EditorKind::FastenerHole => "fastener-hole-case.json",
            EditorKind::PlateEdge => "plate-edge-case.json",
            EditorKind::Thread => "thread-case.json",
            EditorKind::PressureVessel => "pressure-vessel-case.json",
            EditorKind::Preload => "preload-case.json",
            EditorKind::Lug => "lug-case.json",
            // Taper Surface: none, the last session is restored.
            EditorKind::Assembly | EditorKind::Search | EditorKind::Materials | EditorKind::Margins | EditorKind::Taper => "",
        }
    }
}

/// Open the native editor window (`--gpu-editor` / `--gpu-solid [file]`): loads `path` when it exists,
/// otherwise starts from a blank planar member model or the default solid template, which Ctrl/Cmd+S
/// writes to `path`.
pub fn run_native_editor(kind: EditorKind, path: &std::path::Path) -> Result<(), String> {
    #[cfg(feature = "gpu-viewer")]
    {
        window::run_workbench(kind, path)
    }
    #[cfg(not(feature = "gpu-viewer"))]
    {
        let _ = (kind, path);
        Err("rebuild with the gpu-viewer feature to open the native editor".into())
    }
}

/// Open the Toolbench dashboard window (`--gpu-dashboard`).
pub fn run_dashboard() -> Result<(), String> {
    #[cfg(feature = "gpu-viewer")]
    {
        window::run_dashboard()
    }
    #[cfg(not(feature = "gpu-viewer"))]
    {
        Err("rebuild with the gpu-viewer feature to open the dashboard".into())
    }
}

/// Open the native member editor (`--gpu-editor [file]`).
pub fn run_editor(path: &std::path::Path) -> Result<(), String> {
    run_native_editor(EditorKind::Members, path)
}

#[cfg(test)]
mod tests {
    use super::EditorKind;

    #[test]
    fn editor_flags_round_trip_and_unknown_flags_are_not_editors() {
        for k in [EditorKind::Members, EditorKind::Solid, EditorKind::Bushing, EditorKind::BushingStackup, EditorKind::Eccentric, EditorKind::FastenerHole, EditorKind::PlateEdge, EditorKind::Thread, EditorKind::Assembly, EditorKind::Search, EditorKind::Materials, EditorKind::Margins, EditorKind::PressureVessel, EditorKind::Preload, EditorKind::Lug, EditorKind::Taper] {
            assert_eq!(EditorKind::from_flag(k.flag()), Some(k));
        }
        assert_eq!(EditorKind::from_flag("--gpu-viewer"), None);
        assert_ne!(EditorKind::Members.default_file(), EditorKind::Solid.default_file());
    }
}
