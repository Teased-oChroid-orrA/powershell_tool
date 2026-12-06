//! The viewport of the Plate Edge window: the plate as the FE meshes it (graded about the hole), then the deformed model
//! of the last solve coloured by equivalent plastic strain. The scene holds the plate only: the rigid pin, the free edge,
//! the shear-out planes and the edge distance are window overlays (`Authoring::overlay`), because as scene triangles the
//! mesh lines cut through them. The solve is on half the plate (symmetric about the load line); the drawing mirrors it, so the hole and the
//! pin are whole circles and the contour is symmetric (`mirror`).
//!
//! Both views are framed on the same region, the hole, the ligament and the free edge (`Frame`), so the picture does not jump
//! when a result replaces it; the plate beyond the region continues past the viewport.
use super::inputs::PlateEdgeInputs;
use super::Dim;
use super::run::{FeLine, Outcome};
use crate::gpu_viewer::{scene::SceneSource, Scene};
use fea_core::Mesh;
use lug_solver::PlaneMode;
use std::sync::Arc;

pub const KEY_LABELS: [&str; 4] = ["Plate", "Hole wall", "Pin", "Free edge, planes"];
/// The colour key's codes of what the picture draws (`KEY_LABELS` in order).
const PLATE: f32 = 0.0;
const HOLE: f32 = 1.0;

/// How much of the viewport's unit span the framed region fills (the docks and cards cover the rest).
const FILL: f64 = 0.75;

/// The FE line the picture shows: the one asked for (the 3D solid, or plane strain), else the other family.
pub fn pick_fields(o: &Outcome, dim: Dim) -> Option<&FeLine> {
    let order = match dim {
        Dim::Three => ["3D solid", "2D plane strain", "2D plane stress"],
        Dim::Two => ["2D plane strain", "2D plane stress", "3D solid"],
    };
    order.iter().find_map(|l| o.lines.iter().find(|x| x.label == *l && x.fields.is_some()))
}

/// Where the shear-out planes are drawn (the upper half, model frame: hole centre at the origin, free edge at `x = -e`; the
/// lower half is the mirror image) and what they were derived from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planes {
    pub wall: [f64; 2],
    pub edge: [f64; 2],
    pub source: PlaneSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneSource {
    /// The scan over the elastic field (`edge_check::shear`).
    Elastic,
    /// The ridge of equivalent plastic strain of an FE line (`lug_solver::shear_path`), by the line's label.
    Fe(&'static str),
    /// Nothing derived yet: the tangents to the hole toward the edge.
    Tangent,
}

impl Planes {
    /// The caption of the drawn planes.
    pub fn caption(&self) -> String {
        match self.source {
            PlaneSource::Elastic => "shear-out planes (derived from elastic field)".into(),
            PlaneSource::Fe(label) => format!("shear-out planes (derived from FE, {})", label.replace("2D plane ", "").replace("3D solid", "3D")),
            PlaneSource::Tangent => "shear-out planes (tangents, not derived yet)".into(),
        }
    }
}

/// The planes to draw: the FE line's ridge when a result of that line is shown and has one, else the elastic scan, else the
/// tangents to the hole.
pub fn planes(inputs: &PlateEdgeInputs, outcome: Option<&Outcome>, dim: Dim, result: bool) -> Planes {
    let r = 0.5 * inputs.hole_diameter();
    if let Some(o) = outcome {
        if let Some(path) = result.then(|| pick_fields(o, dim)).flatten().and_then(|l| l.last().shear.as_ref().ok().map(|p| (l.label, p))) {
            return Planes { wall: path.1.wall, edge: path.1.edge_pt, source: PlaneSource::Fe(path.0) };
        }
        if let Some(best) = o.modes.as_ref().ok().and_then(|m| m.shear_scan.as_ref().ok()).map(|s| s.best) {
            let phi = best.start_deg.to_radians();
            return Planes { wall: [-r * phi.cos(), r * phi.sin()], edge: [-inputs.edge, best.edge_y], source: PlaneSource::Elastic };
        }
    }
    Planes { wall: [0.0, r], edge: [-inputs.edge, r], source: PlaneSource::Tangent }
}

/// The region both views are framed on, in the model's inches (hole centre at the origin, the free edge at `x = -e`, the load
/// line along `y = 0`, the plate drawn mirrored to both sides of it): the free edge and a little beyond, two hole diameters
/// past the hole and two above and below the load line.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub d: f64,
    pub e: f64,
    centre: [f64; 2],
    span: f64,
}

impl Frame {
    pub fn of(inputs: &PlateEdgeInputs) -> Self {
        let (d, e) = (inputs.hole_diameter(), inputs.edge);
        let (x0, x1, y0, y1) = (-(e + 0.3 * d), 2.2 * d, -2.2 * d, 2.2 * d);
        Self { d, e, centre: [0.5 * (x0 + x1), 0.5 * (y0 + y1)], span: (x1 - x0).max(y1 - y0) }
    }
    /// A model point as a scene point (the scene's unit span is the framed region at `FILL`).
    pub fn xy(&self, x: f64, y: f64) -> [f32; 2] {
        [((x - self.centre[0]) / self.span * FILL) as f32, ((y - self.centre[1]) / self.span * FILL) as f32]
    }
    pub fn point(&self, x: f64, y: f64) -> [f32; 3] {
        let [a, b] = self.xy(x, y);
        [a, b, 0.0]
    }
    /// The pin as drawn: its radius (never more than the hole's) and its centre on the load line, resting on the loaded side.
    pub fn pin(&self, pin_dia: f64) -> (f64, f64) {
        let r = 0.5 * self.d;
        let rp = (0.5 * pin_dia).min(0.999 * r);
        (rp, -(r - rp))
    }
}

/// Map a scene built from `mesh` (normalised on its own bounding box by `Scene::from_frames`) onto the framed region.
fn reframe(scene: &mut Scene, mesh: &Mesh, f: &Frame) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.nodes {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
    let mid: [f64; 3] = std::array::from_fn(|a| 0.5 * (lo[a] + hi[a]));
    let k = span * FILL / f.span;
    let off = [(mid[0] - f.centre[0]) * FILL / f.span, (mid[1] - f.centre[1]) * FILL / f.span, mid[2] * FILL / f.span];
    for p in &mut scene.positions {
        *p = std::array::from_fn(|a| (f64::from(p[a]) * k + off[a]) as f32);
    }
    for s in &mut scene.samples {
        for a in 0..3 {
            s[a] = (f64::from(s[a]) * k) as f32;
        }
    }
    // Deformation drawn to scale (the scene's automatic gain exaggerates it several times, which made the hole look larger
    // than the picture's); the gain keys still scale it.
    scene.gain = 1.0;
}

/// Appends the mirror image of a scene about the plane `y = y0` (scene coordinates): positions and every frame's samples
/// (the displacement's y component changes sign, the scalar is copied), the triangles with reversed winding so their
/// orientation stays valid, and any nodal scalar fields. Nodes on the plane are shared by the two halves, so the seam is
/// closed and draws no edge line, and faces lying in the plane (a 3D mesh's symmetry face) are dropped.
fn mirror(scene: &mut Scene, y0: f32) {
    let n = scene.positions.len();
    let frames = scene.times.len();
    let on_plane = |p: &[f32; 3]| (p[1] - y0).abs() < 1e-6;
    // The index of each node's mirror image: itself on the plane, a new node otherwise.
    let mut twin = Vec::with_capacity(n);
    let mut total = n;
    for p in &scene.positions {
        twin.push(if on_plane(p) {
            None
        } else {
            total += 1;
            Some(total - 1)
        });
    }
    let image = |i: usize| twin[i].unwrap_or(i) as u32;
    // A 3D mesh has faces lying in the plane (the symmetry face): they are inside the whole plate now, so they go.
    let inside: Vec<u32> = scene.triangles.chunks_exact(3).filter(|t| !t.iter().all(|&i| twin[i as usize].is_none())).flatten().copied().collect();
    scene.triangles = inside;
    let flipped: Vec<u32> = scene.triangles.chunks_exact(3).flat_map(|t| [image(t[0] as usize), image(t[2] as usize), image(t[1] as usize)]).collect();
    scene.triangles.extend(flipped);
    let old = std::mem::take(&mut scene.samples);
    scene.samples = (0..frames)
        .flat_map(|f| {
            let block = &old[f * n..(f + 1) * n];
            let extra = block.iter().zip(&twin).filter(|(_, t)| t.is_some()).map(|(v, _)| [v[0], -v[1], v[2], v[3]]);
            block.iter().copied().chain(extra).collect::<Vec<_>>()
        })
        .collect();
    let extra: Vec<[f32; 3]> = scene.positions.iter().zip(&twin).filter(|(_, t)| t.is_some()).map(|(p, _)| [p[0], 2.0 * y0 - p[1], p[2]]).collect();
    scene.positions.extend(extra);
    for field in &mut scene.fields {
        let extra: Vec<f32> = field.values.iter().zip(&twin).filter(|(_, t)| t.is_some()).map(|(v, _)| *v).collect();
        field.values.extend(extra);
    }
}

pub fn build(inputs: &PlateEdgeInputs, name: &str, outcome: Option<&Outcome>, dim: Dim) -> Result<Scene, String> {
    if let Some(line) = outcome.and_then(|o| pick_fields(o, dim)) {
        let f = line.fields.as_ref().expect("picked for its fields");
        let last = line.last();
        let label = format!("{name} | {} | {} elements around, {} dof | pin load at 0.1 D travel {:.0} lbf | deformation to scale", line.label, last.around, last.dofs, last.collapse);
        let mut scene = SceneSource { mesh: Arc::new(f.mesh.clone()), displacement: f.u.clone(), values: f.plastic.clone(), period: None, label, field_label: "Equivalent plastic strain".into(), fields: Vec::new() }.build()?;
        let frame = Frame::of(inputs);
        reframe(&mut scene, &f.mesh, &frame);
        mirror(&mut scene, frame.xy(0.0, 0.0)[1]);
        return Ok(scene);
    }
    picture(inputs, name)
}

/// The plate before any solve, the hole wall in its own colour.
fn picture(inputs: &PlateEdgeInputs, name: &str) -> Result<Scene, String> {
    let case = inputs.picture_case()?;
    let fe = case.lug(PlaneMode::Strain);
    let mesh = &fe.model.mesh;
    let r = 0.5 * case.dia;
    let values: Vec<f64> = mesh.nodes.iter().map(|p| if p[0].hypot(p[1]) < r * (1.0 + 1e-6) { f64::from(HOLE) } else { f64::from(PLATE) }).collect();
    let n = mesh.nodes.len();
    let label = format!("{name} | hole {:.4} in, edge {:.3} in", case.dia, inputs.edge);
    let mut scene = SceneSource { mesh: Arc::new(mesh.clone()), displacement: vec![0.0; 2 * n], values, period: None, label, field_label: "part (see color key)".into(), fields: Vec::new() }.build()?;
    // The geometry view reads the values as the colour key's codes 0..3 (`KEY_LABELS`), not as a contour.
    scene.range = [0.0, 3.0];
    let frame = Frame::of(inputs);
    reframe(&mut scene, &mesh, &frame);
    mirror(&mut scene, frame.xy(0.0, 0.0)[1]);
    Ok(scene)
}

/// The pin of a result (drawn by the window as an `OverlayKind::Disc`, like the pin before a run): it
/// started touching the loaded side of the hole and moved `0.1 D` toward the free edge, so the deformed hole reads as the pin
/// and the open crescent behind it, not as a second hole. Its centre on the load line (model x) and its radius.
pub fn pin_disc(f: &Frame, pin_dia: f64) -> (f64, f64) {
    let (rp, cx) = f.pin(pin_dia);
    (cx - lug_solver::bracket::D_OVER_D * f.d, rp)
}

/// Where the edge dimension runs: under the hole.
pub fn dimension_y(d: f64) -> f64 {
    -1.6 * d
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two triangles over a quad (one frame), the second frame displaced: a scene small enough to read.
    fn quad() -> Scene {
        Scene {
            label: "q".into(),
            positions: vec![[0.0, 0.1, 0.0], [1.0, 0.1, 0.0], [1.0, 0.6, 0.0], [0.0, 0.6, 0.0]],
            triangles: vec![0, 1, 2, 0, 2, 3],
            samples: (0..8).map(|i| [0.01 * i as f32, 0.02 * i as f32, 0.0, i as f32]).collect(),
            times: vec![0.0, 1.0],
            range: [0.0, 7.0],
            gain: 1.0,
            harmonic_period: None,
            weld: Vec::new(),
            field_label: String::new(),
            fields: Vec::new(),
        }
    }

    fn area(s: &Scene, t: usize) -> f32 {
        let p = |k: usize| s.positions[s.triangles[3 * t + k] as usize];
        0.5 * ((p(1)[0] - p(0)[0]) * (p(2)[1] - p(0)[1]) - (p(2)[0] - p(0)[0]) * (p(1)[1] - p(0)[1]))
    }

    #[test]
    fn the_mirror_doubles_the_scene_about_the_plane_and_keeps_every_triangle_oriented() {
        let mut s = quad();
        mirror(&mut s, 0.1);
        assert!(s.validate().is_ok());
        // Two of the four nodes lie on the plane and are shared: 6 nodes, 4 triangles, 6 samples per frame.
        assert_eq!((s.positions.len(), s.triangles.len() / 3, s.samples.len()), (6, 4, 12));
        let (lo, hi) = s.positions.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        assert!((lo + hi - 0.2).abs() < 1e-6, "the box is symmetric about y = 0.1: {lo} {hi}");
        for t in 0..2 {
            assert!(area(&s, t) > 0.0 && area(&s, t + 2) > 0.0, "the mirrored triangle has the same orientation as its original");
        }
        // Each frame is mirrored on its own: frame 1 starts after frame 0's 6 samples; the mirrored node 2 (original node 2 is
        // off the plane) has the displacement's y reversed and the scalar copied.
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(close(s.samples[6 + 2], [0.06, 0.12, 0.0, 6.0]));
        assert!(close(s.samples[6 + 4], [0.06, -0.12, 0.0, 6.0]));
    }
}
