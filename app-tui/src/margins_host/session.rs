//! The list: which case files are in it, what each said when it was last run, and the background worker that runs them.
//! Nothing here writes a case file; the only files written are the report and the CSV the person asks for.

use super::scan::{self, Found};
use crate::gpu_viewer::editor::rollup::{self, Ctl, Evaluation, Kind, Verdict};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// How often the listed files are looked at for a change.
const LOOK: Duration = Duration::from_secs(2);

pub struct Row {
    pub id: u64,
    pub path: PathBuf,
    /// `None`: the file is not a case that could be told apart (the error says why).
    pub kind: Option<Kind>,
    /// `None`: waiting, running, or cancelled before it ran. `Err`: it could not be evaluated.
    pub result: Option<Result<Evaluation, String>>,
    pub queued: bool,
    pub secs: f64,
    /// The file's time when the shown result was computed.
    ran_at: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub flags: Vec<String>,
}

impl Row {
    pub fn verdict(&self) -> Option<Verdict> {
        match &self.result {
            Some(Ok(e)) => Some(e.verdict),
            Some(Err(_)) => Some(Verdict::Unreadable),
            None => None,
        }
    }
    pub fn margin(&self) -> Option<f64> {
        self.result.as_ref()?.as_ref().ok()?.margin
    }
    pub fn file_name(&self) -> String {
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }
}

struct Job {
    id: u64,
    path: PathBuf,
    kind: Kind,
}

enum Msg {
    Start(u64),
    Stage(u64, String),
    Done(u64, Result<Evaluation, String>, Option<SystemTime>, f64),
}

struct Worker {
    queue: Arc<Mutex<VecDeque<Job>>>,
    cancel: Arc<AtomicBool>,
    from: Receiver<Msg>,
}

struct Current {
    id: u64,
    stage: String,
    since: Instant,
}

#[derive(Default)]
pub struct Session {
    pub rows: Vec<Row>,
    pub sources: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub notes: Vec<String>,
    worker: Option<Worker>,
    current: Option<Current>,
    /// Cases of the batch that is running: how many there are and how many have answered.
    total: usize,
    done: usize,
    next: u64,
    looked: Option<Instant>,
    /// Bumped on every change the page must see.
    pub revision: u64,
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn spawn(queue: Arc<Mutex<VecDeque<Job>>>, cancel: Arc<AtomicBool>) -> Result<Worker, String> {
    let (to, from) = std::sync::mpsc::channel();
    let (jobs, stop) = (queue.clone(), cancel.clone());
    std::thread::Builder::new()
        .name("margin-summary".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Some(job) = jobs.lock().ok().and_then(|mut q| q.pop_front()) else { break };
                if to.send(Msg::Start(job.id)).is_err() {
                    break;
                }
                let started = Instant::now();
                // The time is taken before the read, so an edit made while the solver runs shows as changed.
                let at = modified(&job.path);
                let stage = |what: &str| {
                    let _ = to.send(Msg::Stage(job.id, what.to_string()));
                };
                let ctl = Ctl { cancel: stop.clone(), stage: &stage };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let text = scan::read(&job.path)?;
                    rollup::evaluate(job.kind, &job.path, &text, &ctl).map(Evaluation::finish)
                }))
                .unwrap_or_else(|_| Err("its solver stopped with an internal error".into()));
                if to.send(Msg::Done(job.id, result, at, started.elapsed().as_secs_f64())).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| format!("the background worker did not start: {e}"))?;
    Ok(Worker { queue, cancel, from })
}

impl Session {
    pub fn running(&self) -> bool {
        self.worker.is_some()
    }

    /// Put the found files in the list and run the new ones.
    pub fn add(&mut self, found: Found, source: &Path) {
        if !self.sources.iter().any(|p| p == source) {
            self.sources.push(source.to_path_buf());
        }
        for path in found.skipped {
            if !self.skipped.contains(&path) {
                self.skipped.push(path);
            }
        }
        for note in found.notes {
            if !self.notes.contains(&note) {
                self.notes.push(note);
            }
        }
        let mut fresh = Vec::new();
        for (path, kind) in found.cases {
            if self.rows.iter().any(|r| r.path == path) {
                continue;
            }
            self.next += 1;
            let (kind, result) = match kind {
                Ok(k) => (Some(k), None),
                Err(why) => (None, Some(Err(why))),
            };
            let modified = modified(&path);
            self.rows.push(Row { id: self.next, path, kind, result, queued: false, secs: 0.0, ran_at: modified, modified, flags: Vec::new() });
            fresh.push(self.next);
        }
        self.queue(&fresh);
        self.look(true);
        self.revision += 1;
    }

    pub fn add_file(&mut self, path: &Path) {
        let mut found = Found::default();
        found.add_file(path);
        self.add(found, path);
    }

    pub fn add_folder(&mut self, folder: &Path) {
        let mut found = Found::default();
        found.add_folder(folder);
        self.add(found, folder);
    }

    /// Queue these rows, the cheap kinds first.
    fn queue(&mut self, ids: &[u64]) {
        let mut jobs: Vec<Job> = Vec::new();
        for row in &mut self.rows {
            if !ids.contains(&row.id) || row.queued || self.current.as_ref().is_some_and(|c| c.id == row.id) {
                continue;
            }
            let Some(kind) = row.kind else { continue };
            row.queued = true;
            row.result = None;
            jobs.push(Job { id: row.id, path: row.path.clone(), kind });
        }
        if jobs.is_empty() {
            return;
        }
        jobs.sort_by_key(|j| j.kind.cost());
        if self.worker.is_none() {
            self.total = 0;
            self.done = 0;
        }
        self.total += jobs.len();
        match &self.worker {
            Some(w) => {
                if let Ok(mut q) = w.queue.lock() {
                    q.extend(jobs);
                }
            }
            None => self.start(Arc::new(Mutex::new(jobs.into()))),
        }
        self.revision += 1;
    }

    fn start(&mut self, queue: Arc<Mutex<VecDeque<Job>>>) {
        match spawn(queue, Arc::new(AtomicBool::new(false))) {
            Ok(w) => self.worker = Some(w),
            Err(why) => {
                self.notes.push(why.clone());
                for row in self.rows.iter_mut().filter(|r| r.queued) {
                    row.queued = false;
                    row.result = Some(Err(why.clone()));
                }
            }
        }
    }

    pub fn rerun(&mut self, id: u64) {
        self.reclassify(id);
        self.queue(&[id]);
    }

    pub fn rerun_all(&mut self) {
        let ids: Vec<u64> = self.rows.iter().map(|r| r.id).collect();
        for &id in &ids {
            self.reclassify(id);
        }
        self.queue(&ids);
    }

    /// Every listed row whose file or linked file changed, or that was cancelled before it ran.
    pub fn rerun_changed(&mut self) {
        self.look(true);
        let ids: Vec<u64> = self.rows.iter().filter(|r| r.kind.is_some() && (r.ran_at != r.modified || r.result.is_none() || r.flags.iter().any(|f| f.starts_with("linked")))).map(|r| r.id).collect();
        for &id in &ids {
            self.reclassify(id);
        }
        self.queue(&ids);
    }

    /// The file may hold another workbench's case now, or have become readable.
    fn reclassify(&mut self, id: u64) {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else { return };
        match scan::read(&row.path).and_then(|t| Kind::detect(&t)) {
            Ok(Some(k)) => row.kind = Some(k),
            Ok(None) => {
                row.kind = None;
                row.result = Some(Err("not a case file of any workbench".into()));
            }
            Err(why) => {
                row.kind = None;
                row.result = Some(Err(why));
            }
        }
        row.modified = modified(&row.path);
        row.ran_at = row.modified;
        self.revision += 1;
    }

    /// Stop the batch. A solver with no interrupt finishes its file in the background and its answer is dropped.
    pub fn cancel(&mut self) {
        let Some(w) = self.worker.take() else { return };
        w.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut q) = w.queue.lock() {
            q.clear();
        }
        self.current = None;
        for row in &mut self.rows {
            row.queued = false;
        }
        self.revision += 1;
    }

    /// Take a row out of the list.
    pub fn remove(&mut self, id: u64) {
        if let Some(w) = &self.worker {
            if let Ok(mut q) = w.queue.lock() {
                let before = q.len();
                q.retain(|j| j.id != id);
                self.total -= before - q.len();
            }
        }
        self.rows.retain(|r| r.id != id);
        self.revision += 1;
    }

    pub fn clear(&mut self) {
        self.cancel();
        let revision = self.revision;
        let next = self.next;
        *self = Self { revision: revision + 1, next, ..Self::default() };
    }

    /// Take the worker's answers and look at the files now and then. True: the page must be told.
    pub fn poll(&mut self) -> bool {
        let before = self.revision;
        let mut finished = false;
        while let Some(w) = &self.worker {
            match w.from.try_recv() {
                Ok(Msg::Start(id)) => {
                    self.current = Some(Current { id, stage: "reading".into(), since: Instant::now() });
                    self.revision += 1;
                }
                Ok(Msg::Stage(id, stage)) => {
                    if let Some(c) = self.current.as_mut().filter(|c| c.id == id) {
                        c.stage = stage;
                        self.revision += 1;
                    }
                }
                Ok(Msg::Done(id, result, at, secs)) => {
                    self.current = None;
                    self.done += 1;
                    if let Some(row) = self.rows.iter_mut().find(|r| r.id == id) {
                        row.queued = false;
                        row.result = Some(result);
                        row.ran_at = at;
                        row.secs = secs;
                        finished = true;
                    }
                    self.revision += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // Cases added after the worker found its queue empty start a new one.
                    let queue = w.queue.clone();
                    let left = queue.lock().map_or(0, |q| q.len());
                    self.worker = None;
                    self.current = None;
                    if left > 0 {
                        self.start(queue);
                    }
                    self.revision += 1;
                    break;
                }
            }
        }
        self.look(finished);
        self.revision != before
    }

    /// Flags that come from the files around each case. Every `LOOK`, or at once with `now`.
    pub fn look(&mut self, now: bool) {
        if !now && self.looked.is_some_and(|t| t.elapsed() < LOOK) {
            return;
        }
        self.looked = Some(Instant::now());
        for row in &mut self.rows {
            let at = modified(&row.path);
            let flags = flags_of(row, at);
            if flags != row.flags || at != row.modified {
                row.flags = flags;
                row.modified = at;
                self.revision += 1;
            }
        }
    }

    /// Rows in the table's order: worst verdict first, then the lowest margin; rows not yet run last.
    pub fn sorted(&self) -> Vec<&Row> {
        let mut rows: Vec<&Row> = self.rows.iter().collect();
        rows.sort_by(|a, b| {
            let rank = |r: &Row| r.verdict().map_or(Verdict::ALL.len(), |v| v as usize);
            rank(a).cmp(&rank(b)).then_with(|| a.margin().unwrap_or(f64::INFINITY).total_cmp(&b.margin().unwrap_or(f64::INFINITY))).then_with(|| a.path.cmp(&b.path))
        });
        rows
    }

    pub fn snapshot(&self) -> Value {
        let count = |v: Verdict| self.rows.iter().filter(|r| r.verdict() == Some(v)).count();
        let run = self.running().then(|| {
            let (name, kind, stage, secs) = self
                .current
                .as_ref()
                .and_then(|c| self.rows.iter().find(|r| r.id == c.id).map(|r| (r.file_name(), r.kind.map_or("", Kind::label), c.stage.clone(), c.since.elapsed().as_secs_f64())))
                .unwrap_or_default();
            json!({"done": self.done, "total": self.total, "name": name, "kind": kind, "stage": stage, "secs": format!("{secs:.1}")})
        });
        let rows: Vec<Value> = self
            .sorted()
            .into_iter()
            .map(|r| {
                let running = self.current.as_ref().is_some_and(|c| c.id == r.id);
                let eval = r.result.as_ref().and_then(|x| x.as_ref().ok());
                let checks: Vec<Value> = eval.map_or_else(Vec::new, |e| {
                    e.checks.iter().map(|c| json!({"name": c.name, "ms": c.margin.map(margin_text), "neg": c.margin.is_some_and(|m| m < 0.0), "state": state_word(c.state), "note": c.note, "advisory": c.advisory})).collect()
                });
                let counted = eval.map_or((0, 0), tally);
                json!({
                    "id": r.id,
                    "file": r.file_name(),
                    "path": r.path.display().to_string(),
                    "name": eval.map_or("", |e| e.name.as_str()),
                    "kind": r.kind.map_or("", Kind::label),
                    "verdict": r.verdict().map(Verdict::label),
                    "state": if running { "running" } else if r.queued { "waiting" } else if r.result.is_none() { "not run" } else { "done" },
                    "governing": match &r.result { Some(Ok(e)) => e.governing.clone(), Some(Err(why)) => why.clone(), None => String::new() },
                    "ms": r.margin().map(margin_text),
                    "msValue": r.margin().filter(|m| m.is_finite()),
                    "met": counted.0,
                    "of": counted.1,
                    "checks": checks,
                    "notes": eval.map_or_else(Vec::new, |e| e.notes.clone()),
                    "flags": r.flags,
                    "saved": r.modified.map(time_text),
                    "secs": format!("{:.1}", r.secs),
                })
            })
            .collect();
        json!({
            "rows": rows,
            "counts": Verdict::ALL.iter().map(|&v| json!({"verdict": v.label(), "n": count(v)})).collect::<Vec<_>>(),
            "run": run,
            "sources": self.sources.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "skipped": self.skipped.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "notes": self.notes,
            "changed": self.rows.iter().filter(|r| r.kind.is_some() && !r.queued && (r.result.is_none() || r.flags.iter().any(|f| f.starts_with("changed") || f.starts_with("linked")))).count(),
        })
    }
}

fn flags_of(row: &Row, at: Option<SystemTime>) -> Vec<String> {
    let mut flags = Vec::new();
    if at.is_none() {
        flags.push("file is gone".to_string());
        return flags;
    }
    if row.result.is_some() && row.ran_at != at {
        flags.push("changed since this run".into());
    }
    let newer = |p: &Path| modified(p).zip(at).is_some_and(|(other, this)| other > this);
    let older = |p: &Path| modified(p).zip(at).is_some_and(|(other, this)| other < this);
    if older(&row.path.with_extension("report.txt")) {
        flags.push("report older than case".into());
    }
    if newer(&row.path.with_extension("recovery.json")) {
        flags.push("unsaved edits in recovery file".into());
    }
    if let Some(Ok(e)) = &row.result {
        if !e.skipped.is_empty() {
            flags.push(format!("{} input{} not applied", e.skipped.len(), if e.skipped.len() == 1 { "" } else { "s" }));
        }
        for dep in &e.depends {
            if newer(dep) {
                let name = dep.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                flags.push(format!("linked case {name} is newer"));
            }
        }
    }
    flags
}

/// Checks met out of checks that state an outcome.
pub fn tally(e: &Evaluation) -> (usize, usize) {
    let counted: Vec<_> = e.checks.iter().filter(|c| !c.advisory && c.state != rollup::State::Info).collect();
    (counted.iter().filter(|c| c.state == rollup::State::Met).count(), counted.len())
}

pub fn margin_text(m: f64) -> String {
    if m.is_finite() {
        crate::theme::fmt_margin(m)
    } else if m > 0.0 {
        "∞".into()
    } else {
        "-∞".into()
    }
}

pub fn state_word(s: rollup::State) -> &'static str {
    match s {
        rollup::State::Met => "MET",
        rollup::State::Warn => "WARN",
        rollup::State::Failed => "NOT MET",
        rollup::State::Info => "INFO",
    }
}

pub fn time_text(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string()
}
