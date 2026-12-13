//! The Bushing workbench in the native window: the press-fit analysis of `toolboxes::bushing` (the same inputs, solver,
//! pass / fail checks, verified fixes and edge-distance cross-check) drawn as three fixed panes (`ui::Workbench`): the
//! inputs, the views (a 3D picture coloured by the closed-form Lame field, `drawing`, and two dimensioned sections,
//! `sketch`) and the results, install force first. The views follow the inputs; nothing is meshed while editing.
//!
//! The finite-element model of the joint (`fe`, a `SolidSession` over a derived `Problem`) is used two ways: "Quick FE
//! check" solves it here as a check on the closed-form pressure, and "Send joint to FEM" opens it in the FEA Workbench
//! (`handoff`). Nothing here computes engineering results: `bushing-solver`, `edge-check` and the FE kernel do.
pub(super) mod rollup;
mod cards;
pub mod drawing;
pub mod fe;
pub mod file;
mod library;
mod picker;
pub mod sketch;

use super::{
    authoring::{Authoring, Card},
    camera::Camera,
    handoff,
    session::{EditorAction, Key, KeyResult, Mods},
    solid::{SolidAction, SolidSession},
};
use crate::gpu_viewer::{
    bench::Bench,
    controller::StandardView,
    menu::{Item, Menu},
    ui::{DockItem, RibbonTab, TreeNode, ValueCard, Workbench, WorkbenchView},
    Scene,
};
use crate::toolboxes::bushing::{
    advice::{CheckKind, Keep, Severity},
    edge_check::{self, EdgeCheckRun},
    model::{self, FieldRow, NumberTarget},
    BushingState, EdgeRequest,
};
use file::BushingFile;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// What a click in the Bushing workbench asks for (carried by `EditorAction::Bushing`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BushingAct {
    /// An input row: edit the number, cycle the choice or open the picker behind it.
    Row(FieldRow),
    /// Choose a fit preset directly from the segmented input control.
    FitType(model::FitType),
    /// A material of the catalog (`.0` true: the bushing's, else the housing's).
    PickMaterial(bool, usize),
    /// An entry of the bore (reamer) picker, the bushing ID picker, the friction picker.
    PickBore(usize),
    PickId(usize),
    PickFriction(usize),
    /// Leave the picker for typing the number.
    TypeValue(NumberTarget),
    ClosePicker,
    /// Open the library card behind the open picker; an action of the library card.
    ManageLibrary,
    Manage(library::ManageAct),
    /// Run the edge-distance cross-check (`.0`: with the contact FE).
    EdgeCheck(bool),
    EdgeCv(Option<&'static str>),
    CancelEdgeCheck,
    /// Show the fixes for a failing check, or all of them.
    ShowFixes(CheckKind),
    AllFixes,
    /// Declare a value critical (or not): the options offered stop changing it.
    ToggleKeep(Keep),
    SelectFix(usize),
    ApplyFix(usize),
    /// Show the Send dialog; close it; send (the case is saved first and opens in the FEA workbench, and comes back
    /// through the FEA workbench's Send).
    SendDialog,
    CloseDialog,
    ConfirmSend,
    /// Choose the plane or the 3D solid model in the Send dialog.
    SendSolid(bool),
    /// Solve the joint's FE model here as a check on the closed-form pressure; cancel it.
    QuickFe,
    CancelSolve,
    ClearFeaHandoff,
    /// Which views the centre shows, what the 3D picture is coloured by, the quarter cut, the standard view again.
    View(WorkbenchView),
    Field(drawing::Field),
    QuarterCut,
    ResetView,
    /// Show or hide the checks behind the verdict.
    Why,
    Undo,
    Redo,
    Save,
    Export,
    ReloadFromDisk,
    OverwriteSave,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PromptTarget {
    Input(FieldRow),
    EdgeCv(Option<&'static str>),
}

struct Prompt {
    target: PromptTarget,
    text: String,
    /// Nothing typed yet: the first character replaces the value instead of extending it.
    fresh: bool,
}

pub struct BushingSession {
    stackup: Option<super::stackup_transfer::StackupTransfer>,
    st: BushingState,
    fea: SolidSession,
    path: PathBuf,
    name: String,
    dirty: bool,
    undo: Vec<BushingFile>,
    redo: Vec<BushingFile>,
    prompt: Option<Prompt>,
    picker: Option<picker::Picker>,
    /// The library card (and the picker it came from, reopened when it closes).
    manager: Option<(picker::Kind, Box<dyn library::Manage>)>,
    /// Where the libraries are read and written; `None` is the app's data folder (tests use a temporary one).
    library_dir: Option<PathBuf>,
    status: String,
    /// Why there is no FE picture (the inputs describe no bushing in a housing yet).
    fe_note: Option<String>,
    /// The problem last handed to the FE session.
    fe_key: Option<fea_problem::Problem>,
    edge_jobs: Vec<(u64, Receiver<Option<EdgeCheckRun>>)>,
    /// Only the fixes of this check are listed (`None`: all of them).
    fix_kind: Option<CheckKind>,
    /// One-shot right-pane tab focus signal (`("fixes" | "cross", seq)`).
    focus_tab: Option<(&'static str, u64)>,
    focus_seq: u64,
    save_conflict: bool,
    /// The checks behind the verdict are listed.
    why: bool,
    /// What the 3D picture is coloured by, and whether a quarter is cut away.
    field: drawing::Field,
    quarter_cut: bool,
    /// Which views the centre shows.
    show: WorkbenchView,
    /// A standard view asked for (Reset view), taken by the window.
    pending_view: Option<StandardView>,
    dialog_open: bool,
    /// The Send dialog sends the 3D solid model instead of the plane one.
    send_solid: bool,
    /// The 3D picture is up to date with the inputs and the view settings.
    drawn: bool,
    /// The case file's modification time when this window last read or wrote it: another time means another window changed it.
    stamp: Option<std::time::SystemTime>,
    saved_revision: Option<String>,
    fea_handoff: Option<handoff::FeaHandoffResult>,
    fea_handoff_stale: bool,
    fea_result_rev: Option<String>,
    beat_at: std::time::Instant,
    watch_at: std::time::Instant,
}

impl Drop for BushingSession {
    fn drop(&mut self) {
        handoff::clear_beat(&self.path);
    }
}

const UNDO_LIMIT: usize = 100;

impl BushingSession {
    pub fn new(file: &BushingFile, path: PathBuf) -> Self {
        let mut st = BushingState::default();
        let skipped = file.apply(&mut st.model);
        let status = if skipped.is_empty() { String::new() } else { format!("Not applied from the file: {}.", skipped.join("; ")) };
        let blank = fea_problem::templates::by_name(fea_problem::templates::BUSHED_LUG).expect("the bushed-lug template exists");
        let fea = SolidSession::new(blank, path.with_extension("fe.json"));
        let mut s = Self {
            stackup: file.stackup.clone(),
            st,
            fea,
            name: if file.name.is_empty() { path.file_stem().and_then(|n| n.to_str()).unwrap_or("Bushing").to_string() } else { file.name.clone() },
            path,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            prompt: None,
            picker: None,
            manager: None,
            library_dir: None,
            status,
            fe_note: None,
            fe_key: None,
            edge_jobs: Vec::new(),
            fix_kind: None,
            focus_tab: None,
            focus_seq: 0,
            save_conflict: false,
            why: false,
            field: drawing::Field::Hoop,
            quarter_cut: true,
            show: WorkbenchView::Split,
            pending_view: None,
            dialog_open: false,
            send_solid: false,
            drawn: false,
            stamp: None,
            saved_revision: None,
            fea_handoff: None,
            fea_handoff_stale: false,
            fea_result_rev: None,
            beat_at: std::time::Instant::now(),
            watch_at: std::time::Instant::now(),
        };
        s.stamp = handoff::stamp(&s.path);
        s.saved_revision = crate::persistence::revision(&s.path);
        s.fea_result_rev = crate::persistence::revision(&handoff::result_path(&handoff::fea_path(&s.path)));
        s.refresh_fea();
        s
    }

    /// A session on `path` when it holds a bushing file, else on the workbench defaults (saved there by Ctrl/Cmd+S).
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = if path.exists() { BushingFile::from_json(&std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?)? } else { BushingFile::capture(&model::BushingModel::default(), "") };
        Ok(Self::new(&file, path.to_path_buf()))
    }

    pub fn model(&self) -> &model::BushingModel {
        &self.st.model
    }
    fn request_tab(&mut self, tab: &'static str) {
        self.focus_seq += 1;
        self.focus_tab = Some((tab, self.focus_seq));
    }
    pub fn fea(&self) -> &SolidSession {
        &self.fea
    }
    /// Read and write the libraries in `dir` instead of the app's data folder (tests and the window self test).
    pub fn set_library_dir(&mut self, dir: PathBuf) {
        self.library_dir = Some(dir);
    }

    // ------------------------------------------------------------------ editing

    fn snapshot(&self) -> BushingFile {
        let mut file=BushingFile::capture(&self.st.model, &self.name);
        file.stackup=self.stackup.clone();
        file
    }
    /// Record the state before an edit so Undo can return to it.
    fn checkpoint(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub(super) fn active_fea(&self) -> Option<&handoff::FeaHandoffResult> {
        self.fea_handoff.as_ref().filter(|_| !self.fea_handoff_stale)
    }
    /// The inputs changed: the pictures and the FE model follow, and what the last fix did is no longer news.
    fn changed(&mut self) {
        self.dirty = true;
        self.st.last_applied = None;
        self.st.input_error = None;
        if self.fea_handoff.is_some() {
            self.fea_handoff_stale = true;
        }
        self.refresh_fea();
    }
    /// Hand the FE session the problem for the current inputs (it is meshed and solved only when Quick FE check asks), and
    /// redraw the 3D picture.
    fn refresh_fea(&mut self) {
        self.drawn = false;
        match fe::housing_problem(&self.st.model) {
            Ok(p) => {
                self.fe_note = None;
                if self.fe_key.as_ref() != Some(&p) {
                    self.fea.set_derived(p.clone());
                    self.fe_key = Some(p);
                }
            }
            Err(why) => self.fe_note = Some(why),
        }
    }
    fn set_from(&mut self, file: &BushingFile) {
        self.stackup=file.stackup.clone();
        let skipped = file.apply(&mut self.st.model);
        if !skipped.is_empty() {
            self.status = format!("Not applied: {}.", skipped.join("; "));
        }
        self.dirty = true;
        self.refresh_fea();
    }
    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.set_from(&prev);
        }
    }
    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.set_from(&next);
        }
    }
    fn save(&mut self) {
        if crate::persistence::revision(&self.path) != self.saved_revision {
            self.save_conflict = true;
            self.status = "Save conflict: file changed externally. Use Reload from disk or Overwrite in File menu.".into();
            return;
        }
        self.write_to_disk();
    }
    fn write_to_disk(&mut self) {
        match crate::persistence::write(&self.path, self.snapshot().to_json()) {
            Ok(()) => {
                self.dirty = false;
                self.save_conflict = false;
                self.stamp = handoff::stamp(&self.path);
                self.saved_revision = crate::persistence::revision(&self.path);
                self.status = format!("Saved {}.", self.path.display());
            }
            Err(e) => self.status = format!("Could not save {}: {e}", self.path.display()),
        }
    }
    fn reload_from_disk(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            self.status = format!("Could not read {}.", self.path.display());
            return;
        };
        match BushingFile::from_json(&text) {
            Ok(f) => {
                self.undo.push(self.snapshot());
                self.redo.clear();
                let skipped = f.apply(&mut self.st.model);
                self.changed();
                self.dirty = false;
                self.save_conflict = false;
                self.stamp = handoff::stamp(&self.path);
                self.saved_revision = crate::persistence::revision(&self.path);
                self.status = if skipped.is_empty() { "Reloaded from disk.".into() } else { format!("Reloaded; skipped: {}.", skipped.join("; ")) };
            }
            Err(e) => self.status = format!("Could not parse {}: {e}", self.path.display()),
        }
    }
    /// Hand the case to the FEA workbench: the file is saved first (what comes back goes into it), the derived model written.
    fn send_to_fea(&mut self) {
        self.dialog_open = false;
        if self.dirty || !self.path.exists() {
            self.save();
            if self.dirty {
                return;
            }
        }
        let built = if self.send_solid { fe::solid_problem(&self.st.model) } else { fe::housing_problem(&self.st.model) };
        self.fea_result_rev = crate::persistence::revision(&handoff::result_path(&handoff::fea_path(&self.path)));
        self.status = match built.and_then(|p| handoff::open_in_fea(&self.path, crate::gpu_viewer::EditorKind::Bushing, &p)) {
            Ok(msg) => msg,
            Err(e) => format!("Could not open the FEA workbench: {e}"),
        };
    }
    /// Make the next `poll` look at the case file (tests; otherwise it looks every 400 ms).
    #[cfg(test)]
    pub(crate) fn make_watch_due(&mut self) {
        self.watch_at = std::time::Instant::now() - std::time::Duration::from_secs(5);
    }
    /// Every 400 ms: keep the heartbeat while this case is linked to an FEA file, and take in changes or FEA results when
    /// the FEA workbench closes or sends back (unless unsaved edits conflict).
    fn watch(&mut self) -> bool {
        if self.watch_at.elapsed() < std::time::Duration::from_millis(400) {
            return false;
        }
        self.watch_at = std::time::Instant::now();
        let fea = handoff::fea_path(&self.path);
        if handoff::Link::exists(&fea) && self.beat_at.elapsed() >= std::time::Duration::from_secs(2) {
            self.beat_at = std::time::Instant::now();
            handoff::beat(&self.path);
        }
        let mut updated = false;
        let rev = crate::persistence::revision(&self.path);
        let now = handoff::stamp(&self.path);
        if now != self.stamp || (rev != self.saved_revision && !self.dirty) {
            self.stamp = now;
            if let Some(text) = now.and_then(|_| std::fs::read_to_string(&self.path).ok()) {
                if self.dirty {
                    self.status = "The case file changed on disk (the FEA workbench sent a model); this window has unsaved edits: save to keep them, or reopen the file for the new inputs.".into();
                    updated = true;
                } else {
                    match BushingFile::from_json(&text) {
                        Ok(f) => {
                            self.undo.push(self.snapshot());
                            self.redo.clear();
                            let skipped = f.apply(&mut self.st.model);
                            self.changed();
                            self.dirty = false;
                            self.saved_revision = crate::persistence::revision(&self.path);
                            self.status = if skipped.is_empty() { "Updated from the FEA workbench.".into() } else { format!("Updated from the FEA workbench; not applied: {}.", skipped.join("; ")) };
                        }
                        Err(why) => {
                            self.status = format!("The case file changed on disk but cannot be read: {why}");
                        }
                    }
                    updated = true;
                }
            }
        }
        let res_rev = crate::persistence::revision(&handoff::result_path(&fea));
        if res_rev.is_some() && res_rev != self.fea_result_rev {
            self.fea_result_rev = res_rev;
            if let Some(res) = handoff::read_fea_result(&fea) {
                self.fea_handoff = Some(res.clone());
                self.fea_handoff_stale = false;
                self.status = format!("Updated all results from FEA Workbench ({}, {} nodes, {} elements).", res.analysis, res.nodes, res.elements);
                updated = true;
            }
        }
        updated
    }
    /// The report text beside the file (`name.report.txt`).
    fn export(&mut self) {
        let target = self.path.with_extension("report.txt");
        match crate::persistence::write(&target, self.st.report_text()) {
            Ok(()) => self.status = format!("Report written to {}.", target.display()),
            Err(e) => self.status = format!("Could not write {}: {e}", target.display()),
        }
    }

    // ------------------------------------------------------------------ rows and prompts

    fn rows(&self) -> Vec<FieldRow> {
        model::field_rows(&self.st.model)
    }
    /// A click (or Enter) on an input row.
    fn activate_row(&mut self, row: FieldRow) {
        match row {
            FieldRow::Header(_) => {}
            FieldRow::Number(NumberTarget::BoreDia) => self.open_picker(picker::Kind::Bore),
            FieldRow::Number(NumberTarget::IdBushing) => self.open_picker(picker::Kind::Id),
            FieldRow::Number(NumberTarget::Friction) => self.open_picker(picker::Kind::Friction),
            FieldRow::OpenHousingMaterialPicker => self.open_picker(picker::Kind::Housing),
            FieldRow::OpenBushingMaterialPicker => self.open_picker(picker::Kind::Bushing),
            FieldRow::Number(t) => self.begin_prompt(row, model::format_for_edit(self.st.model.number_value(t))),
            FieldRow::Tol(g) => self.begin_prompt(row, self.st.model.tolerance_edit_text(g)),
            _ => {
                self.checkpoint();
                self.st.activate(row);
                self.changed();
            }
        }
    }
    fn begin_prompt(&mut self, row: FieldRow, text: String) {
        self.picker = None;
        self.prompt = Some(Prompt { target: PromptTarget::Input(row), text, fresh: true });
    }
    fn commit_prompt(&mut self) {
        let Some(p) = self.prompt.take() else { return };
        match p.target {
            PromptTarget::EdgeCv(id) => {
                self.status = match p.text.trim().parse::<f64>().map_err(|_| "Enter a number between 0 and 100 percent".to_string()).and_then(|v| self.st.set_edge_cv(id, v)) {
                    Ok(true) => "Uncertainty changed; edge check reruns after 400 ms. Settings last this session only.".into(),
                    Ok(false) => String::new(),
                    Err(why) => format!("Uncertainty not changed: {why}"),
                };
            }
            PromptTarget::Input(FieldRow::Number(t)) => match p.text.trim().parse::<f64>() {
                Ok(v) if v.is_finite() => {
                    // Typing the value it already has is not an edit: no undo step, no recompute, no new mesh.
                    if v != self.st.model.number_value(t) {
                        self.checkpoint();
                        self.st.model.commit_number(t, v);
                        self.changed();
                    }
                }
                _ => self.status = format!("{} not changed: {:?} is not a number.", t.label(), p.text.trim()),
            },
            PromptTarget::Input(FieldRow::Tol(g)) => {
                self.checkpoint();
                match self.st.model.commit_tolerance_text(g, &p.text) {
                    Ok(()) => self.changed(),
                    Err(why) => {
                        self.undo.pop();
                        self.status = format!("Tolerance not changed: {why}");
                    }
                }
            }
            _ => {}
        }
    }
    fn prompt_char(&mut self, c: char) {
        let Some(p) = &mut self.prompt else { return };
        let ok = match p.target {
            PromptTarget::Input(FieldRow::Tol(_)) => c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | ' ' | '/' | ',' | '\u{b1}'),
            _ => c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'),
        };
        // A tolerance is two figures; converted from SI each can be 22 characters.
        if ok && p.text.len() < 80 {
            if std::mem::take(&mut p.fresh) {
                p.text.clear();
            }
            p.text.push(c);
        }
    }

    // ------------------------------------------------------------------ checks, fixes, edge check

    fn run_effects(&mut self, effects: Vec<EdgeRequest>) {
        for EdgeRequest { id, input, cfg } in effects {
            let (tx, rx) = channel();
            let spawned = std::thread::Builder::new().name("bushing-edge-check".into()).spawn(move || {
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| edge_check::execute(input, &cfg))).ok();
                let _ = tx.send(run);
            });
            match spawned {
                Ok(_) => self.edge_jobs.push((id, rx)),
                Err(e) => {
                    self.st.edge_job = None;
                    self.status = format!("Could not start the edge check: {e}");
                }
            }
        }
    }
    fn start_edge_check(&mut self, deep: bool) {
        let effects = self.st.start_edge_check(deep);
        self.run_effects(effects);
        if effects_started(&self.st) {
            self.status.clear();
        } else if let Some(why) = self.st.input_error.take() {
            self.status = why;
        }
    }
    fn apply_fix(&mut self, i: usize) {
        self.checkpoint();
        self.st.rec_selected = i;
        match self.st.model.apply_recommendation(i) {
            Some(summary) => {
                self.status = format!("Applied: {summary}");
                self.st.rec_selected = 0;
                self.changed();
                self.st.last_applied = Some(summary);
            }
            None => {
                self.undo.pop();
                self.status = "That fix needs a manual change: see its note.".into();
            }
        }
    }
    fn failing(&self) -> usize {
        self.st.model.checks.iter().filter(|c| c.severity == Severity::Fail).count()
    }
    fn edge_current(&self) -> bool {
        self.st.edge_check.as_ref().is_some_and(|r| !edge_check::is_stale_with(&self.st.model, &self.st.edge_settings, r))
    }

    // ------------------------------------------------------------------ dispatch

    fn do_act(&mut self, a: BushingAct) {
        // A message stays until the next thing the person does.
        self.status.clear();
        match a {
            BushingAct::Row(r) => self.activate_row(r),
            BushingAct::FitType(fit_type) => {
                if self.st.model.fit_type != fit_type {
                    self.checkpoint();
                    self.st.model.select_fit_type(fit_type);
                    self.changed();
                }
            }
            BushingAct::PickMaterial(bushing, i) => {
                self.checkpoint();
                if bushing {
                    self.st.model.select_bushing_material(i);
                } else {
                    self.st.model.select_housing_material(i);
                }
                self.picker = None;
                self.changed();
            }
            BushingAct::PickBore(i) => self.pick_bore(i),
            BushingAct::PickId(i) => self.pick_id(i),
            BushingAct::PickFriction(i) => self.pick_friction(i),
            BushingAct::TypeValue(t) => self.begin_prompt(FieldRow::Number(t), model::format_for_edit(self.st.model.number_value(t))),
            BushingAct::ClosePicker => self.picker = None,
            BushingAct::ManageLibrary => self.open_manager(),
            BushingAct::Manage(a) => self.manage(a),
            BushingAct::EdgeCheck(deep) => {
                self.start_edge_check(deep);
                self.request_tab("cross");
            }
            BushingAct::EdgeCv(id) => {
                if let Some((_, _, cv)) = self.st.edge_settings.rows(&self.st.model).into_iter().find(|(row, _, _)| *row == id) {
                    self.picker = None;
                    self.prompt = Some(Prompt { target: PromptTarget::EdgeCv(id), text: edge_check::cv_percent(cv), fresh: true });
                }
            }
            BushingAct::CancelEdgeCheck => {
                self.st.cancel_edge_check();
                self.edge_jobs.clear();
            }
            BushingAct::ShowFixes(k) => {
                self.fix_kind = Some(k);
                self.st.rec_selected = self.st.model.recommendations.iter().position(|r| r.fixes == k).unwrap_or(0);
                self.request_tab("fixes");
            }
            BushingAct::AllFixes => {
                self.fix_kind = None;
                self.st.rec_selected = 0;
                self.request_tab("fixes");
            }
            BushingAct::ToggleKeep(k) => {
                self.st.model.keep.toggle(k);
                self.dirty = true;
            }
            BushingAct::SelectFix(i) => self.st.rec_selected = i,
            BushingAct::ApplyFix(i) => self.apply_fix(i),
            BushingAct::Undo => self.undo(),
            BushingAct::Redo => self.redo(),
            BushingAct::Save => self.save(),
            BushingAct::Export => self.export(),
            BushingAct::ReloadFromDisk => self.reload_from_disk(),
            BushingAct::OverwriteSave => self.write_to_disk(),
            BushingAct::SendDialog => match self.send_availability() {
                Ok(()) => {
                    self.picker = None;
                    self.prompt = None;
                    self.dialog_open = true;
                }
                Err(why) => self.status = format!("Cannot send to the FEA Workbench: {why}."),
            },
            BushingAct::CloseDialog => self.dialog_open = false,
            BushingAct::SendSolid(on) => self.send_solid = on,
            BushingAct::ConfirmSend => self.send_to_fea(),
            BushingAct::QuickFe => match self.quick_fe_availability() {
                // The solve meshes what it needs: nothing is meshed while the inputs are edited.
                Ok(()) => {
                    self.fea.do_action(SolidAction::Solve);
                    self.request_tab("cross");
                }
                Err(why) => self.status = format!("Quick FE check not run: {why}."),
            },
            BushingAct::CancelSolve => self.fea.do_action(SolidAction::CancelSolve),
            BushingAct::ClearFeaHandoff => {
                self.fea_handoff = None;
                self.fea_handoff_stale = false;
                self.status = "Showing closed-form Lamé results.".into();
            }
            BushingAct::View(v) => self.show = v,
            BushingAct::Field(f) => {
                self.field = f;
                self.drawn = false;
            }
            BushingAct::QuarterCut => {
                self.quarter_cut = !self.quarter_cut;
                self.drawn = false;
            }
            BushingAct::ResetView => self.pending_view = Some(StandardView::Isometric),
            BushingAct::Why => self.why = !self.why,
        }
    }
}

/// An edge check is running for the state (the request was accepted).
fn effects_started(st: &BushingState) -> bool {
    st.edge_job.is_some()
}

impl Authoring for BushingSession {
    fn bench(&self) -> Bench {
        Bench::Static
    }
    fn benches(&self) -> Vec<Bench> {
        Vec::new()
    }
    fn key_labels(&self) -> [&'static str; 4] {
        drawing::KEY_LABELS
    }
    fn path(&self) -> &Path {
        &self.path
    }
    fn act(&mut self, action: EditorAction) {
        if let EditorAction::Bushing(a) = action {
            self.do_act(a);
        }
    }
    fn key(&mut self, key: Key, mods: Mods) -> KeyResult {
        if self.prompt.is_some() {
            match key {
                Key::Escape => self.prompt = None,
                Key::Enter => self.commit_prompt(),
                Key::Backspace => {
                    if let Some(p) = &mut self.prompt {
                        if std::mem::take(&mut p.fresh) {
                            p.text.clear();
                        } else {
                            p.text.pop();
                        }
                    }
                }
                Key::Char(c) => self.prompt_char(c),
                _ => {}
            }
            return KeyResult::Handled;
        }
        if self.manager.is_some() {
            if key == Key::Escape {
                self.manage(library::ManageAct::Back);
            }
            return KeyResult::Handled;
        }
        if self.picker.is_some() {
            if key == Key::Escape {
                self.picker = None;
            }
            return KeyResult::Handled;
        }
        if self.dialog_open {
            match key {
                Key::Escape => self.dialog_open = false,
                Key::Enter => self.do_act(BushingAct::ConfirmSend),
                _ => {}
            }
            return KeyResult::Handled;
        }
        match key {
            Key::Char(c) if mods.command && c.eq_ignore_ascii_case(&'s') => self.save(),
            Key::Char(c) if mods.command && c.eq_ignore_ascii_case(&'z') => {
                if mods.shift {
                    self.redo()
                } else {
                    self.undo()
                }
            }
            Key::Char(c) if mods.command && c.eq_ignore_ascii_case(&'y') => self.redo(),
            Key::Enter if mods.command => self.do_act(BushingAct::QuickFe),
            Key::Escape if self.st.edge_job.is_some() => self.do_act(BushingAct::CancelEdgeCheck),
            Key::Escape if self.fea.solving() => self.do_act(BushingAct::CancelSolve),
            Key::Char(_) if mods.command => return KeyResult::Unhandled,
            _ => return KeyResult::Unhandled,
        }
        KeyResult::Handled
    }
    // The FE picture is read-only: the inputs are the model, so a click on it picks nothing.
    fn click(&mut self, _px: [f32; 2], _size: [f32; 2], _cam: &Camera) -> bool {
        false
    }
    fn select_at(&mut self, _px: [f32; 2], _size: [f32; 2], _cam: &Camera) {}
    fn take_view(&mut self) -> Option<StandardView> {
        self.pending_view.take()
    }
    fn scene(&mut self) -> Result<Scene, String> {
        self.drawn = true;
        let field = self.field;
        drawing::scene(&self.st.model, &self.name, field, self.quarter_cut).or_else(|why| Ok(super::drawing::empty(format!("Nothing to draw: {why}"), [0.0, 1.0])))
    }
    fn needs_scene(&self) -> bool {
        !self.drawn
    }
    fn poll(&mut self) -> bool {
        let mut changed = self.fea.poll() | self.watch();
        // Finished edge checks, and the automatic re-run once the inputs have stopped changing.
        let mut done = Vec::new();
        self.edge_jobs.retain(|(id, rx)| match rx.try_recv() {
            Ok(run) => {
                done.push((*id, run));
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                done.push((*id, None));
                false
            }
        });
        for (id, run) in done {
            changed = true;
            match run {
                Some(run) => self.st.finish_edge_check(id, run),
                None if self.st.edge_job.as_ref().is_some_and(|job| job.id == id) => {
                    self.st.edge_job = None;
                    self.status = "The edge check stopped unexpectedly.".into();
                }
                None => {}
            }
        }
        let effects = self.st.auto_edge_check();
        if !effects.is_empty() {
            self.run_effects(effects);
            changed = true;
        }
        changed
    }
    fn prompting(&self) -> bool {
        self.prompt.is_some()
    }
    fn solving(&self) -> bool {
        self.fea.solving()
    }
    fn solving_for(&self) -> Option<std::time::Duration> {
        self.fea.solve_elapsed()
    }
    fn status(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        if let Some(j) = &self.st.edge_job {
            return format!("Edge check running ({:.0} s)...", j.started.elapsed().as_secs_f32());
        }
        if let Some(why) = &self.fe_note {
            return format!("Nothing to draw yet: {why}.");
        }
        if self.fea.solving() || self.fea.current_solution().is_some() {
            return self.fea.status.clone();
        }
        String::new()
    }
    fn set_status(&mut self, text: String) {
        self.status = text;
    }
    fn title(&self) -> String {
        format!("Bushing | {}{}", self.name, if self.dirty { " *" } else { "" })
    }
    fn restore_recovery(&mut self) -> Result<(), String> {
        let text = std::fs::read_to_string(self.path.with_extension("recovery.json"))
            .map_err(|e| e.to_string())?;
        let f = BushingFile::from_json(&text)?;
        self.undo.push(self.snapshot());
        self.set_from(&f);
        self.dirty = true;
        Ok(())
    }
    fn recovery_json(&self) -> Result<String, String> {
        Ok(self.snapshot().to_json())
    }
    fn dirty(&self) -> bool {
        self.dirty
    }
    // The picture is facets, not a mesh: no mesh lines.
    fn default_mesh_lines(&self) -> bool {
        false
    }
    fn geometry_view(&self) -> bool {
        self.field == drawing::Field::Parts
    }
    fn shows_result(&self) -> bool {
        !self.geometry_view()
    }
    fn field_unit(&self, _label: &str) -> String {
        if self.geometry_view() {
            String::new()
        } else {
            "psi".into()
        }
    }
    fn value_card(&self) -> Option<ValueCard> {
        match &self.manager {
            Some((_, m)) => Some(m.card()),
            None => self.picker_card(),
        }
    }
    fn card_field(&mut self, index: usize, text: String) {
        match &mut self.manager {
            Some((_, m)) => m.field(index, text),
            None => self.picker_field(index, text),
        }
    }
    // Three fixed panes instead of the tree, ribbon and inspector.
    fn tree(&self) -> Vec<TreeNode> {
        Vec::new()
    }
    fn properties(&self) -> Vec<DockItem> {
        super::authoring::flatten([self.input_cards(), self.result_cards()].concat())
    }
    fn inspector(&self) -> Vec<Card> {
        Vec::new()
    }
    fn ribbon(&self) -> Vec<RibbonTab> {
        Vec::new()
    }
    fn workbench(&self) -> Option<Workbench> {
        Some(self.workbench_data())
    }
    fn has_workbench(&self) -> bool {
        true
    }
    fn menus(&self) -> Vec<Menu> {
        self.menu_bar()
    }
    fn context_menu(&self) -> Vec<Item> {
        self.menu_bar().into_iter().find(|m| m.title == "View").map(|m| m.items).unwrap_or_default()
    }
    fn field_hints(&self) -> Vec<(String, String)> {
        let m = &self.st.model;
        self.rows()
            .into_iter()
            .filter(|r| !matches!(r, FieldRow::Header(_)))
            .map(|r| {
                let label = crate::toolboxes::bushing::report::row_text(m.tolerance_mode, r);
                (label.to_string(), model::field_hint(r).to_string())
            })
            .filter(|(_, h)| !h.is_empty())
            .collect()
    }
    fn focus_tab(&self) -> Option<(String, u64)> {
        self.focus_tab.map(|(tab, seq)| (tab.to_string(), seq))
    }
    fn study(&self) -> Option<super::authoring::Study> {
        let targets: Vec<NumberTarget> = self
            .rows()
            .into_iter()
            .filter_map(|r| match r {
                FieldRow::Number(t) => Some(t),
                _ => None,
            })
            .collect();
        if targets.is_empty() {
            return None;
        }
        let knobs = targets
            .iter()
            .map(|&t| super::authoring::Knob { label: t.label().to_string(), value: self.st.model.number_value(t) })
            .collect();
        let base = self.st.model.clone();
        let eval = Box::new(move |i: usize, v: f64| -> Result<(f64, String), String> {
            let &target = targets.get(i).ok_or_else(|| "invalid knob index".to_string())?;
            if !v.is_finite() {
                return Err("non-finite value".to_string());
            }
            let mut m = base.clone();
            m.set_number(target, v);
            m.recompute_output();
            let gov = &m.output.governing;
            if !gov.margin.is_finite() {
                return Err(format!("{} margin is not finite", gov.name));
            }
            Ok((gov.margin, gov.name.to_string()))
        });
        Some(super::authoring::Study { margin_name: "Governing margin".to_string(), knobs, eval })
    }
}

#[cfg(test)]
mod tests;
