//! A saved set of load-case results, so a reopened model need not be solved again. Two lines of JSON: a header (format,
//! schema, checksum of the body) and the body. Solved results are stored with their mesh (each distinct mesh once); superposed
//! combinations are stored as a mark and added up again from their cases. Numbers round-trip exactly.
//!
//! Loading is a trust boundary: the size is bounded, the checksum, schema, counts, indices and finiteness are checked, and a set
//! that was solved for another model (or another imported mesh file) is refused with the reason, never adapted.
use crate::case_set::{CaseSet, Data, Entry, EntryKind};
use crate::mesh_store::{fnv64, linear_record, mesh_of, KeyRecord, MeshRecord};
use crate::problem::Problem;
use crate::solve::{PassInfo, Solved, Summary};
use fea_core::thermal::{Conductivity, ThermalProps};
use fea_core::mesh::Aniso;
use fea_core::{Mesh, Model, J2};
use mechanics_core::hardening::Hardening;
use serde::{Deserialize, Serialize};

pub const SCHEMA: u32 = 1;
const FORMAT: &str = "gs-load-case-results";
/// Largest file read or written.
pub const MAX_BYTES: usize = 512 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Header {
    format: String,
    schema: u32,
    check: String,
}

#[derive(Serialize, Deserialize)]
struct Body {
    problem: Problem,
    import: Option<String>,
    notes: Vec<String>,
    meshes: Vec<StoredMesh>,
    entries: Vec<StoredEntry>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct StoredMesh {
    mesh: MeshRecord,
    /// What the linear record does not carry, one per block.
    extras: Vec<BlockExtra>,
}

#[derive(Serialize, Deserialize, PartialEq, Default)]
struct BlockExtra {
    aniso: Option<AnisoRecord>,
    plasticity: Option<PlasticRecord>,
    thermal: Option<ThermalRecord>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct AnisoRecord {
    d: [[f64; 6]; 6],
    c: [[f64; 6]; 6],
    alpha: Option<[f64; 6]>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct PlasticRecord {
    law: Vec<(f64, f64)>,
    large_strain: bool,
    neo_hookean: bool,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct ThermalRecord {
    /// One `(0, k)` pair with `table = false`, or the table.
    conductivity: Vec<(f64, f64)>,
    table: bool,
    capacity: f64,
}

#[derive(Serialize, Deserialize)]
struct StoredEntry {
    name: String,
    combination: bool,
    index: usize,
    data: StoredData,
}

#[derive(Serialize, Deserialize)]
enum StoredData {
    Solved(Box<StoredSolved>),
    /// A combination added up from its cases.
    Superposed,
    Failed(String),
}

#[derive(Serialize, Deserialize)]
struct StoredSolved {
    problem: Problem,
    mesh: usize,
    u: Vec<f64>,
    temperature: Option<Vec<f64>>,
    plastic: Option<Vec<f64>>,
    nodal: Vec<[f64; 6]>,
    summary: Summary,
    history: Vec<PassInfo>,
    zz_eta: Vec<f64>,
}

/// The fingerprint of an imported mesh file's text, as a set records it.
pub fn import_fingerprint(text: &str) -> String {
    fnv64(text)
}

/// The fingerprint of a mesh's nodes and connectivity: what a node or element number counts in.
pub fn mesh_fingerprint(m: &Mesh) -> String {
    let conn: Vec<&[usize]> = m.blocks.iter().map(|b| b.conn.as_slice()).collect();
    fnv64(&serde_json::to_string(&(&m.nodes, conn)).unwrap_or_default())
}

/// Whether the results of a set solved for `solved` are results of `now`: everything but which case is active and which
/// features a case suppresses on screen. Compared as saved, so a model read back from its file equals the one in memory.
fn same_model(solved: &Problem, now: &Problem) -> bool {
    let key = |p: &Problem| serde_json::to_value(Problem { active_case: 0, case_features: Vec::new(), ..p.clone() }).ok();
    key(solved).is_some_and(|k| Some(k) == key(now))
}

fn stored_mesh(m: &Mesh) -> StoredMesh {
    let extras = m
        .blocks
        .iter()
        .map(|b| BlockExtra {
            aniso: b.material.aniso.map(|a| AnisoRecord { d: a.d, c: a.c, alpha: a.alpha }),
            plasticity: b.plasticity.map(|p| PlasticRecord { law: p.law.points().to_vec(), large_strain: p.large_strain, neo_hookean: p.neo_hookean }),
            thermal: b.thermal.as_ref().map(|t| match &t.conductivity {
                Conductivity::Constant(k) => ThermalRecord { conductivity: vec![(0.0, *k)], table: false, capacity: t.capacity },
                Conductivity::Table(points) => ThermalRecord { conductivity: points.clone(), table: true, capacity: t.capacity },
            }),
        })
        .collect();
    StoredMesh { mesh: linear_record(KeyRecord::default(), m), extras }
}

fn loaded_mesh(s: &StoredMesh) -> Result<Mesh, String> {
    let mut mesh = mesh_of(&s.mesh)?;
    if s.extras.len() != mesh.blocks.len() {
        return Err("the block data does not match the element blocks".into());
    }
    for (block, extra) in mesh.blocks.iter_mut().zip(&s.extras) {
        block.material.aniso = extra.aniso.as_ref().map(|a| Aniso { d: a.d, c: a.c, alpha: a.alpha });
        block.plasticity = match &extra.plasticity {
            Some(p) => Some(J2 { law: Hardening::table(&p.law)?, large_strain: p.large_strain, neo_hookean: p.neo_hookean }),
            None => None,
        };
        block.thermal = match &extra.thermal {
            Some(t) => {
                let conductivity = if t.table {
                    if t.conductivity.is_empty() {
                        return Err("an empty conductivity table".into());
                    }
                    Conductivity::Table(t.conductivity.clone())
                } else {
                    Conductivity::Constant(t.conductivity.first().ok_or("a missing conductivity")?.1)
                };
                Some(ThermalProps { conductivity, capacity: t.capacity })
            }
            None => None,
        };
    }
    Ok(mesh)
}

fn finite(values: &[f64]) -> bool {
    values.iter().all(|v| v.is_finite())
}

/// The text of a saved result set.
pub fn encode(set: &CaseSet) -> Result<String, String> {
    let mut meshes: Vec<StoredMesh> = Vec::new();
    let mut entries = Vec::with_capacity(set.entries.len());
    for e in &set.entries {
        let data = match &e.data {
            Err(why) => StoredData::Failed(why.clone()),
            Ok(Data::Superposed(_)) => StoredData::Superposed,
            Ok(Data::Solved(s)) => {
                // JSON has no infinity or NaN: such a result is not saved rather than read back as something else.
                if !(finite(&s.u) && s.nodal.iter().all(|n| finite(n)) && finite(&s.zz_eta) && s.temperature.as_deref().is_none_or(finite) && s.plastic.as_deref().is_none_or(finite)) {
                    return Err(format!("the result of '{}' holds a value that is not a finite number", e.name));
                }
                let m = stored_mesh(&s.model.mesh);
                let mesh = meshes.iter().position(|x| *x == m).unwrap_or_else(|| {
                    meshes.push(m);
                    meshes.len() - 1
                });
                StoredData::Solved(Box::new(StoredSolved { problem: s.problem.clone(), mesh, u: s.u.clone(), temperature: s.temperature.clone(), plastic: s.plastic.clone(), nodal: s.nodal.clone(), summary: s.summary.clone(), history: s.history.clone(), zz_eta: s.zz_eta.clone() }))
            }
        };
        let (combination, index) = match e.kind {
            EntryKind::Case(i) => (false, i),
            EntryKind::Combination(i) => (true, i),
        };
        entries.push(StoredEntry { name: e.name.clone(), combination, index, data });
    }
    let body = serde_json::to_string(&Body { problem: set.problem.clone(), import: set.import.clone(), notes: set.notes.clone(), meshes, entries }).map_err(|e| e.to_string())?;
    let header = serde_json::to_string(&Header { format: FORMAT.into(), schema: SCHEMA, check: fnv64(&body) }).map_err(|e| e.to_string())?;
    let text = format!("{header}\n{body}\n");
    if text.len() > MAX_BYTES {
        return Err(format!("the results take {} MiB, more than the {} MiB a saved set may hold", text.len() >> 20, MAX_BYTES >> 20));
    }
    Ok(text)
}

/// Read a saved set back as results of `problem` (and, for an imported mesh, of the file whose text is `import_text`).
pub fn decode(text: &str, problem: &Problem, import_text: Option<&str>) -> Result<CaseSet, String> {
    if text.len() > MAX_BYTES {
        return Err("the file is larger than a saved result set may be".into());
    }
    let (header, body) = text.split_once('\n').ok_or("not a saved result set")?;
    let header: Header = serde_json::from_str(header).map_err(|_| "not a saved result set")?;
    if header.format != FORMAT {
        return Err("not a saved result set".into());
    }
    if header.schema != SCHEMA {
        return Err(format!("saved result version {} is not one this program reads ({SCHEMA})", header.schema));
    }
    let body = body.strip_suffix('\n').ok_or("the file is cut short")?;
    if fnv64(body) != header.check {
        return Err("the file is damaged (its checksum does not match)".into());
    }
    let body: Body = serde_json::from_str(body).map_err(|e| format!("unreadable results: {e}"))?;
    if !same_model(&body.problem, problem) {
        return Err("the results were solved for a different version of this model".into());
    }
    if let Some(saved) = &body.import {
        match import_text {
            Some(text) if import_fingerprint(text) == *saved => {}
            Some(_) => return Err("the imported mesh file has changed since the results were solved".into()),
            None => return Err("the imported mesh file the results belong to cannot be read".into()),
        }
    }
    let models: Vec<Model> = body.meshes.iter().map(|m| loaded_mesh(m).and_then(Model::new)).collect::<Result<_, _>>()?;
    let n_cases = body.problem.cases.len().max(1);
    // A combination with ranges has one result per end pattern: the order is that of `Problem::combination_entries`.
    let combos = body.problem.combination_entries();
    if body.entries.len() != n_cases + combos.len() {
        return Err("the number of results does not match the cases and combinations".into());
    }
    let mut set = CaseSet { problem: body.problem, entries: Vec::with_capacity(body.entries.len()), notes: body.notes, import: body.import };
    // Cases come first, so every combination to be added up finds its cases already read.
    for (k, e) in body.entries.into_iter().enumerate() {
        let kind = if e.combination { EntryKind::Combination(e.index) } else { EntryKind::Case(e.index) };
        if e.combination != (k >= n_cases) || e.index != if e.combination { combos[k - n_cases].combo } else { k } {
            return Err("the results are not in the order of the cases and combinations".into());
        }
        let data = match e.data {
            StoredData::Failed(why) => Err(why),
            StoredData::Superposed if e.combination => {
                let terms = combos[k - n_cases].terms.clone();
                Ok(Data::Superposed(Box::new(set.superpose(&terms)?)))
            }
            StoredData::Superposed => return Err("a load case cannot be a sum".into()),
            StoredData::Solved(s) => {
                let s = *s;
                let model = models.get(s.mesh).ok_or("a result names a mesh that is not there")?;
                let (n, dofs, elems) = (model.mesh.nodes.len(), model.mesh.n_dofs(), model.mesh.n_elems());
                if s.u.len() != dofs || s.nodal.len() != n || s.temperature.as_ref().is_some_and(|t| t.len() != n) || s.plastic.as_ref().is_some_and(|t| t.len() != n) || !(s.zz_eta.is_empty() || s.zz_eta.len() == elems) {
                    return Err(format!("the arrays of '{}' do not fit its mesh", e.name));
                }
                Ok(Data::Solved(Box::new(Solved { problem: s.problem, model: model.clone(), u: s.u, temperature: s.temperature, plastic: s.plastic, nodal: s.nodal, summary: s.summary, history: s.history, zz_eta: s.zz_eta })))
            }
        };
        set.entries.push(Entry { name: e.name, kind, data });
    }
    // The caller's active case and case features may differ from the saved ones; the results are of the model as it is.
    set.problem = problem.clone();
    Ok(set)
}
