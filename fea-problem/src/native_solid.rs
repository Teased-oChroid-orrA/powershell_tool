//! The solid editor: read, tessellate and edit a STEP solid with `solid-kernel`'s native pipeline (`AnalyticModel` for the
//! face-tagged surface mesh, `NativeBrep` for the edits). It is the only CAD backend (OpenCascade was retired, ADR-023).
//!
//! Face numbers: the native face order is the order of the face entities in the STEP text, which is also the order of the
//! surface mesh this module produces. A cache made by another kernel numbers faces differently, so an edit finds its flat face by
//! plane (point and normal), never by number.
use crate::assembly_mesh::assembly_cache;
use crate::solid::{finish_import, flat_face, remap_faces, SolidCache, SolidOp, StepImport};
use solid_kernel::analytic_step::{AnalyticModel, Options};
use solid_kernel::cylindrical_step::ChartPolicy;
use solid_kernel::native_brep::NativeBrep;
use solid_kernel::native_surface::{Limits as SurfaceLimits, SampledSurface};
use solid_kernel::step::{inventory, Limits};

/// The sampling chord used when the caller has none (millimetres).
const DEFAULT_CHORD: f64 = 0.05;

/// Read and sample `step` at `chord` mm. A strict read is tried first; a file from another CAD kernel that disagrees with itself
/// by less than a fiftieth of the chord gets the tolerant read (`Options::foreign_cad`, chart canonicalization) on a second try.
fn sample(step: &str, chord: f64) -> Result<(AnalyticModel, SampledSurface), String> {
    let data = inventory(step, Limits::default()).map_err(|e| e.to_string())?;
    let attempt = |opt: Options, policy: ChartPolicy| -> Result<(AnalyticModel, SampledSurface), String> {
        let model = AnalyticModel::read(&data, opt).map_err(|e| e.to_string())?;
        let limits = SurfaceLimits { chart_policy: policy, ..SurfaceLimits::default() };
        let surface = model.sampled_surface(limits, |_| true).map_err(|e| e.to_string())?;
        Ok((model, surface))
    };
    attempt(Options { chord_mm: chord, ..Options::default() }, ChartPolicy::Strict)
        .or_else(|first| attempt(Options::foreign_cad(chord), ChartPolicy::CanonicalizeWithinTolerance).map_err(|second| format!("{first}; tolerant read: {second}")))
}

fn chord_of(deflection: f64) -> f64 {
    if deflection.is_finite() && deflection > 0.0 {
        deflection
    } else {
        DEFAULT_CHORD
    }
}

/// Tessellate STEP text natively (chord deflection `deflection` mm; a non-positive value means the default 0.05 mm).
pub fn tessellate_step_native(step: &str, deflection: f64) -> Result<SolidCache, String> {
    let chord = chord_of(deflection);
    match sample(step, chord) {
        Ok((_, surface)) => Ok(SolidCache::new(step, surface.mesh, chord)),
        // A file of several bodies is an assembly; one that is not keeps the single-body reader's reason.
        Err(single) => assembly_cache(step, chord).map_err(|_| single),
    }
}

/// Read a STEP solid natively: its cache at a thousandth of the bounding-box diagonal and the element size the editor starts with.
pub fn import_step_native(step: &str) -> Result<StepImport, String> {
    if crate::native_tessellated::is_tessellated_solid(step) {
        return crate::native_tessellated::import_tessellated(step);
    }
    // A first, coarse read gives the extent.
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    match sample(step, DEFAULT_CHORD) {
        Ok((model, _)) => {
            for id in model.body().edges.keys() {
                for p in model.edge_points(*id).unwrap_or(&[]) {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
            }
        }
        // Several bodies: the extent of the whole assembly, from its coarse surface.
        Err(single) => {
            let coarse = assembly_cache(step, DEFAULT_CHORD).map_err(|_| single)?;
            for p in &coarse.vertices {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    if !(diag.is_finite() && diag > 0.0) {
        return Err("the STEP solid has no extent".into());
    }
    let cache = tessellate_step_native(step, diag * 1e-3)?;
    Ok(finish_import(cache, lo, hi, diag))
}

/// A native tessellation of `step` in the units of `cache` (faces in the native order, which is the `NativeBrep` face order).
fn native_cache(step: &str, cache: &SolidCache) -> Result<SolidCache, String> {
    let scale = cache.coordinate_scale;
    let (_, surface) = sample(step, chord_of(cache.deflection / scale))?;
    let mut out = SolidCache::new(step, surface.mesh, cache.deflection);
    out.coordinate_scale = scale;
    for v in &mut out.vertices {
        for x in v {
            *x *= scale;
        }
    }
    Ok(out)
}

/// A refusal of the native modeller in the editor's words: the modeller names faces by its own index from 0 (`face 6`), the
/// editor by the cache's `faceN` from 1, and a cache made by another kernel numbers them differently again. Each `face <index>`
/// is renamed to the cache face it is (`remap_faces` on a native tessellation of the same text), so the user can find it.
fn refusal(what: &str, step: &str, cache: &SolidCache, err: String) -> String {
    let map = if err.contains("face ") { native_cache(step, cache).map(|n| remap_faces(&n, cache)).unwrap_or_default() } else { Vec::new() };
    let (mut out, mut rest) = (String::new(), err.as_str());
    while let Some(at) = rest.find("face ") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 5..];
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        match tail[..digits].parse::<usize>() {
            Ok(k) => match map.get(k).copied().flatten() {
                Some(j) => out.push_str(&format!("face{}", j + 1)),
                None => out.push_str(&format!("a face of the STEP solid (native index {k})")),
            },
            Err(_) => out.push_str("face "),
        }
        rest = &tail[digits..];
    }
    out.push_str(rest);
    format!("{what}: {out}")
}

/// Apply `op` natively; returns the new STEP text and its tessellation. A shape the native modeller cannot edit is refused with
/// its reason (`"<what cannot be done>: <why>"`).
pub fn apply_op_native(step: &str, cache: &SolidCache, op: &SolidOp) -> Result<(String, SolidCache), String> {
    if !cache.bodies.is_empty() {
        return Err("this assembly of several bodies cannot be edited: edit a part's own file".into());
    }
    let brep = NativeBrep::from_step_text(step).map_err(|e| refusal("this solid cannot be edited", step, cache, e))?;
    let scale = cache.coordinate_scale;
    let positive = |v: f64, what: &str| if v.is_finite() && v > 0.0 { Ok(()) } else { Err(format!("the {what} must be a positive number")) };
    // The flat face the cache calls `face`, found in the B-rep by its plane and position.
    let flat = |face: usize| -> Result<(usize, [f64; 3]), String> {
        let (mut c, n) = flat_face(cache, face)?;
        for x in &mut c {
            *x /= scale;
        }
        let candidates = brep.planar_faces_through(c, n);
        match candidates.as_slice() {
            [] => Err(format!("face{face} is not a flat face of the solid")),
            [one] => Ok((*one, c)),
            // Coplanar faces (a plate's two halves): the one that holds the centre.
            many => many.iter().copied().find(|f| brep.face_holds(*f, c)).map(|f| (f, c)).ok_or_else(|| format!("the middle of face{face} is not on the face (it has a hole there): the native hole / boss needs a spot on the material")),
        }
    };
    // The face of the B-rep the cache calls `face` when it is a cylinder, and the middle of it (where a hole or boss goes): the
    // faces that carry its vertices, the nearest middle among several (a cylinder split in two).
    let cylinder = |face: usize| -> Result<(usize, [f64; 3]), String> {
        let mut points: Vec<[f64; 3]> = Vec::new();
        for (t, tf) in cache.triangles.iter().zip(&cache.face) {
            if *tf + 1 == face {
                points.extend(t.iter().map(|i| cache.vertices[*i].map(|x| x / scale)));
            }
        }
        let (lo, hi) = cache.vertices.iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), |(lo, hi), v| (std::array::from_fn(|k| lo[k].min(v[k] / scale)), std::array::from_fn(|k| hi[k].max(v[k] / scale))));
        let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
        let mean = points.iter().fold([0.0; 3], |m, p| std::array::from_fn(|k| m[k] + p[k] / points.len() as f64));
        let carrying = brep.faces_carrying(&points, 1e-6 * diag);
        let mut best: Option<(f64, usize, [f64; 3])> = None;
        for f in carrying {
            if let Ok(spot) = brep.cylinder_face_spot(f) {
                let d = (0..3).map(|k| (spot[k] - mean[k]).powi(2)).sum::<f64>();
                if best.as_ref().map_or(true, |b| d < b.0) {
                    best = Some((d, f, spot));
                }
            }
        }
        best.map(|(_, f, spot)| (f, spot)).ok_or_else(|| {
            let kinds: Vec<&str> = brep.faces_carrying(&points, 1e-6 * diag).into_iter().map(|f| solid_kernel::native_brep_cylinder::surface_name(&brep.faces[f].surface)).collect();
            format!("face{face} is a {} face: the native hole and boss work on flat and cylindrical faces (the STEP reader takes cone, sphere and torus faces with one boundary only)", kinds.first().copied().unwrap_or("curved"))
        })
    };
    // A flat face by its plane, else a cylinder face by its surface.
    let place = |face: usize| -> Result<(usize, [f64; 3]), String> {
        match flat(face) {
            Err(e) if e.contains("is curved") => cylinder(face),
            other => other,
        }
    };
    let result = match *op {
        SolidOp::Fillet { radius } => {
            positive(radius, "fillet radius")?;
            brep.fillet_all(radius / scale).map_err(|e| refusal("the edges cannot be filleted", step, cache, e))?
        }
        SolidOp::Hole { face, diameter } => {
            positive(diameter, "hole diameter")?;
            let (f, c) = place(face)?;
            brep.drill(f, c, 0.5 * diameter / scale, None).map_err(|e| refusal("this hole cannot be cut", step, cache, e))?
        }
        SolidOp::Boss { face, diameter, height } => {
            positive(diameter, "boss diameter")?;
            positive(height, "boss height")?;
            let (f, c) = place(face)?;
            brep.boss(f, c, 0.5 * diameter / scale, height / scale).map_err(|e| refusal("this boss cannot be added", step, cache, e))?
        }
    };
    let new_step = result.to_step_text();
    let new_cache = native_cache(&new_step, cache)?;
    Ok((new_step, new_cache))
}
