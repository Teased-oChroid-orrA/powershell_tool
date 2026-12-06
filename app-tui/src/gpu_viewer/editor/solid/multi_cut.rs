//! The section cut on the viewer's scene: the part of the model on the plane normal's side is clipped away (the surface
//! triangles are cut at the plane, their values interpolated), and the cut face from `fea_problem::section::Section` is added
//! with the shown result on it. Scene space is the mesh's bounding box normalised by its longest side, so a plane in model
//! units maps by the same shift and scale as `Scene::from_frames` uses.
use crate::gpu_viewer::scene::Scene;
use fea_core::Mesh;
use fea_problem::section::Section;
use std::collections::HashMap;

/// Clip `scene` (one frame, built by `Scene::from_frames` on `mesh`) at the section's plane keeping the side behind its normal,
/// and add the cut face. `disp` is the nodal displacement the scene was built from (`dim` per node); `fields[0]` the primary
/// scalar and `fields[1..]` the values of `scene.fields`, per node. For a scene recoloured by `Scene::colour_by_element`,
/// `elements` holds the same scalars per element and the cut face takes the value of the element it passes through.
pub(super) fn clip_and_cap(scene: &mut Scene, mesh: &Mesh, section: &Section, disp: &[f64], fields: &[&Vec<f64>], elements: Option<&[Vec<f64>]>) -> Result<(), String> {
    let n = mesh.nodes.len();
    let dim = mesh.dim();
    let vertices = if elements.is_some() { scene.weld.len() } else { n };
    if scene.positions.len() != vertices || scene.samples.len() != vertices || fields.len() != scene.fields.len() + 1 || elements.is_some_and(|e| e.len() != fields.len()) {
        return Err("the section cut needs the single-frame scene of its mesh".into());
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.nodes {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
    let to_scene = |p: [f64; 3]| -> [f32; 3] { std::array::from_fn(|a| ((p[a] - lo[a] - (hi[a] - lo[a]) / 2.0) / span) as f32) };
    let (origin, normal) = (to_scene(section.plane.origin), section.plane.normal.map(|v| v as f32));
    let dist = |p: [f32; 3]| (0..3).map(|a| (p[a] - origin[a]) * normal[a]).sum::<f32>();
    let d: Vec<f32> = scene.positions.iter().map(|p| dist(*p)).collect();
    let keep = |v: u32| d[v as usize] <= 0.0;

    // 1. the surface on the kept side: triangles cut at the plane, the new vertices interpolated along the cut edges
    let mut crossings: HashMap<(u32, u32), u32> = HashMap::new();
    // in an element-coloured scene two elements cut a shared edge each for itself: the two points are one for edge drawing
    let mut welded: HashMap<(u32, u32), u32> = HashMap::new();
    let mut triangles: Vec<u32> = Vec::with_capacity(scene.triangles.len());
    let old = scene.triangles.clone();
    for t in old.chunks_exact(3) {
        let mut poly: Vec<u32> = Vec::with_capacity(4);
        for k in 0..3 {
            let (cur, nxt) = (t[k], t[(k + 1) % 3]);
            if keep(cur) {
                poly.push(cur);
            }
            if keep(cur) != keep(nxt) {
                let (a, b) = (cur.min(nxt), cur.max(nxt));
                let id = *crossings.entry((a, b)).or_insert_with(|| {
                    let s = d[a as usize] / (d[a as usize] - d[b as usize]);
                    let lerp = |x: f32, y: f32| x + s * (y - x);
                    let (pa, pb) = (scene.positions[a as usize], scene.positions[b as usize]);
                    scene.positions.push(std::array::from_fn(|i| lerp(pa[i], pb[i])));
                    let (sa, sb) = (scene.samples[a as usize], scene.samples[b as usize]);
                    scene.samples.push(std::array::from_fn(|i| lerp(sa[i], sb[i])));
                    for f in &mut scene.fields {
                        let v = lerp(f.values[a as usize], f.values[b as usize]);
                        f.values.push(v);
                    }
                    let new = (scene.positions.len() - 1) as u32;
                    if !scene.weld.is_empty() {
                        let (wa, wb) = (scene.weld[a as usize], scene.weld[b as usize]);
                        let first = *welded.entry((wa.min(wb), wa.max(wb))).or_insert(new);
                        scene.weld.push(first);
                    }
                    new
                });
                poly.push(id);
            }
        }
        for k in 1..poly.len().saturating_sub(1) {
            triangles.extend([poly[0], poly[k], poly[k + 1]]);
        }
    }
    scene.triangles = triangles;

    // 2. the cut face, carrying the shown result
    let comps: Vec<Vec<f64>> = (0..dim).map(|c| (0..n).map(|i| disp[i * dim + c] / span).collect()).collect();
    let comp_values: Vec<Vec<f64>> = comps.iter().map(|c| section.values(c)).collect();
    let field_values: Vec<Vec<f64>> = match elements {
        Some(per_element) => per_element.iter().map(|f| section.vertices.iter().map(|v| f[v.element]).collect()).collect(),
        None => fields.iter().map(|f| section.values(f)).collect(),
    };
    let base = scene.positions.len() as u32;
    for (k, v) in section.vertices.iter().enumerate() {
        if !scene.weld.is_empty() {
            scene.weld.push(scene.positions.len() as u32);
        }
        scene.positions.push(to_scene(v.pos));
        let mut s = [0.0f32; 4];
        for c in 0..dim {
            s[c] = comp_values[c][k] as f32;
        }
        s[3] = field_values[0][k] as f32;
        scene.samples.push(s);
        for (f, vals) in scene.fields.iter_mut().zip(&field_values[1..]) {
            f.values.push(vals[k] as f32);
        }
    }
    for t in &section.triangles {
        scene.triangles.extend(t.map(|i| base + i as u32));
    }
    Ok(())
}
