//! Points solved on shapes with known answers.

mod common;

use common::*;
use taper_surface::project::*;
use taper_surface::solve::{self, Status};
use taper_surface::v3::dist;

fn offset(nodes: [&str; 2], distance: f64, side: i8) -> Offset {
    Offset { source: Source::Path { nodes: nodes.map(String::from).to_vec() }, distance, side, extend: true }
}

/// One tapered plane z = 0.1 x over 10 x 6.
fn ramp() -> Project {
    project(&[[0.0, 0.0, 0.0], [10.0, 0.0, 1.0], [10.0, 6.0, 1.0], [0.0, 6.0, 0.0]], &[&[0, 1, 2, 3]])
}

fn one(mut p: Project, method: Method) -> solve::Solved {
    p.points.push(Point { id: "P1".into(), name: String::new(), show: true, method });
    solve::project(&p).points.remove(0)
}

#[test]
fn two_offsets_on_a_tapered_plane() {
    // 2 left of the bottom edge, 3 along the slope from the left edge (walked upward, so +X is its right).
    let got = one(ramp(), Method::Offsets { offsets: vec![offset(["0", "1"], 2.0, 1), offset(["0", "3"], 3.0, -1)], near: None });
    let x = 3.0 / 1.01f64.sqrt();
    assert_eq!(got.status, Status::Ok, "{:?}", got.messages);
    assert!(dist(got.at.as_ref().unwrap().xyz, [x, 2.0, 0.1 * x]) < 1e-6, "{:?}", got.at);
    assert!((got.offsets[1].distance.unwrap() - 3.0).abs() < 1e-6);
}

#[test]
fn point_past_the_edge_is_flagged() {
    let got = one(ramp(), Method::Offsets { offsets: vec![offset(["0", "1"], 1.0, -1), offset(["0", "3"], 3.0, -1)], near: None });
    assert_eq!(got.status, Status::Extrapolated, "{:?}", got.messages);
    let at = got.at.unwrap();
    assert!((at.xyz[1] + 1.0).abs() < 1e-6 && (at.outside - 1.0).abs() < 1e-6, "{at:?}");
}

#[test]
fn xy_point_lies_on_the_exact_surface() {
    let got = one(ramp(), Method::Xy { x: 4.0, y: 3.0, z_near: None });
    assert_eq!(got.status, Status::Ok);
    assert!(dist(got.at.unwrap().xyz, [4.0, 3.0, 0.4]) < 1e-9);
}

#[test]
fn row_is_equally_spaced_along_the_offset_line() {
    let spec = RowSpec { offset: offset(["0", "1"], 1.5, 1), pitch: Some(2.0), count: 0, start_margin: 0.5, end_margin: 0.0, reverse: false, near: None };
    let got = one(ramp(), Method::Row(spec));
    assert_eq!(got.status, Status::Ok, "{:?}", got.messages);
    assert!((got.row_length.unwrap() - 101f64.sqrt()).abs() < 1e-6, "{:?}", got.row_length);
    assert_eq!(got.row.len(), 5);
    for (i, r) in got.row.iter().enumerate() {
        let x = (0.5 + 2.0 * i as f64) / 1.01f64.sqrt();
        assert!(dist(r.at.xyz, [x, 1.5, 0.1 * x]) < 1e-5, "point {i}: {:?}", r.at.xyz);
    }
}

#[test]
fn offset_from_a_cut_line() {
    let cut = Offset { source: Source::Cut { axis: 0, value: 5.0 }, distance: 1.0, side: 1, extend: true };
    let got = one(ramp(), Method::Offsets { offsets: vec![cut, offset(["0", "1"], 2.0, 1)], near: None });
    assert_eq!(got.status, Status::Ok, "{:?}", got.messages);
    let x = 5.0 + 1.0 / 1.01f64.sqrt();
    assert!(dist(got.at.unwrap().xyz, [x, 2.0, 0.1 * x]) < 1e-6);
}

fn flat(w: f64, h: f64) -> Project {
    project(&[[0.0, 0.0, 0.0], [w, 0.0, 0.0], [w, h, 0.0], [0.0, h, 0.0]], &[&[0, 1, 2, 3]])
}

fn from_node(id: &str, distance: f64) -> Offset {
    Offset { source: Source::Node { id: id.into() }, distance, side: 1, extend: true }
}

fn row(offset: Offset, pitch: Option<f64>, count: u32) -> Method {
    Method::Row(RowSpec { offset, pitch, count, start_margin: 0.0, end_margin: 0.0, reverse: false, near: None })
}

/// Half a cylinder of radius `r` about Z in two quarter patches.
fn cylinder(r: f64, length: f64) -> Project {
    let at = |deg: f64, z: f64| [r * deg.to_radians().cos(), r * deg.to_radians().sin(), z];
    let mut p = project(&[at(0.0, 0.0), at(90.0, 0.0), at(180.0, 0.0), at(0.0, length), at(90.0, length), at(180.0, length)], &[&[0, 1, 4, 3], &[1, 2, 5, 4]]);
    for (a, b, deg, z) in [(0, 1, 45.0, 0.0), (1, 2, 135.0, 0.0), (3, 4, 45.0, length), (4, 5, 135.0, length)] {
        p.edges.push(Edge { a: a.to_string(), b: b.to_string(), kind: EdgeKind::Arc, through: vec![at(deg, z)] });
    }
    p
}

#[test]
fn curved_surface_is_refined_to_the_tolerance() {
    let (r, s, h) = (4.0f64, 5.0, 3.0);
    let rim = |side| Offset { source: Source::Path { nodes: ["0", "1", "2"].map(String::from).to_vec() }, distance: h, side, extend: true };
    let want = [r * (s / r).cos(), r * (s / r).sin(), h];
    let found = [(1, 1), (1, -1), (-1, 1), (-1, -1)].into_iter().find_map(|(a, b)| {
        let got = one(cylinder(r, 9.0), Method::Offsets { offsets: vec![rim(a), offset(["0", "3"], s, b)], near: Some(want) });
        got.at.clone().filter(|at| dist(at.xyz, want) < 0.05).map(|at| (got, at))
    });
    let (got, at) = found.expect("one choice of sides gives the point");
    assert!(got.accurate, "{:?}", got.messages);
    assert!(dist(at.xyz, want) < 3e-4, "off by {} ({:?})", dist(at.xyz, want), got.error);
    assert!((at.xyz[0].hypot(at.xyz[1]) - r).abs() < 1e-9, "not on the cylinder");
}

#[test]
fn curved_surface_row_is_equally_spaced() {
    // Along the axial edge, 2 around the surface: z runs the whole length.
    let got = [1, -1]
        .into_iter()
        .map(|side| one(cylinder(4.0, 9.0), row(offset(["0", "3"], 2.0, side), None, 4)))
        .find(|g| g.row.first().is_some_and(|p| p.at.outside < 1e-6 && p.at.xyz[1] > 1.0))
        .expect("a row on the surface");
    assert!((got.row_length.unwrap() - 9.0).abs() < 1e-3, "{:?}", got.row_length);
    for (i, p) in got.row.iter().enumerate() {
        let want = [4.0 * 0.5f64.cos(), 4.0 * 0.5f64.sin(), 3.0 * i as f64];
        assert!(dist(p.at.xyz, want) < 1e-3, "point {i}: {:?} for {want:?}", p.at.xyz);
    }
}

#[test]
fn distance_from_a_node_and_a_line() {
    let got = one(flat(10.0, 6.0), Method::Offsets { offsets: vec![from_node("0", 5.0), offset(["0", "1"], 3.0, 1)], near: None });
    assert_eq!(got.status, Status::Ok, "{:?}", got.messages);
    assert!(dist(got.at.unwrap().xyz, [4.0, 3.0, 0.0]) < 1e-6);
}

#[test]
fn row_around_a_node_follows_the_circle() {
    let got = one(flat(10.0, 6.0), row(from_node("0", 2.0), None, 3));
    assert!((got.row_length.unwrap() - std::f64::consts::PI).abs() < 1e-5, "{:?}", got.row_length);
    let mut angles: Vec<f64> = got.row.iter().map(|p| p.at.xyz[1].atan2(p.at.xyz[0]).to_degrees()).collect();
    angles.sort_by(f64::total_cmp);
    for (a, want) in angles.iter().zip([0.0, 45.0, 90.0]) {
        assert!((a - want).abs() < 1e-2, "{angles:?}");
    }
}

#[test]
fn row_stops_at_the_line_ends_unless_carried_on() {
    let strip = project(&[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 4.0, 0.0], [5.0, 4.0, 0.0], [10.0, 4.0, 0.0]], &[&[0, 1, 4, 3], &[1, 2, 5, 4]]);
    for (extend, want) in [(false, 5.0), (true, 10.0)] {
        let mut o = offset(["0", "1"], 1.0, 1);
        o.extend = extend;
        let got = one(strip.clone(), row(o, Some(2.5), 0));
        assert!((got.row_length.unwrap() - want).abs() < 1e-4, "extend {extend}: {:?} {:?}", got.row_length, got.messages);
        assert_eq!(got.row.len(), if extend { 5 } else { 3 });
    }
}

#[test]
fn three_offsets_agree_or_are_flagged() {
    let three = |d| Method::Offsets { offsets: vec![from_node("0", 5.0), offset(["0", "1"], 3.0, 1), offset(["0", "3"], d, -1)], near: None };
    let good = one(flat(10.0, 6.0), three(4.0));
    assert_eq!(good.status, Status::Ok, "{:?}", good.messages);
    assert!(good.spread.unwrap() < 1e-6);
    let bad = one(flat(10.0, 6.0), three(4.1));
    assert_eq!(bad.status, Status::Disagree, "{:?}", bad.messages);
    assert!(bad.spread.unwrap() > 0.05 && dist(bad.at.unwrap().xyz, [4.05, 3.0, 0.0]) < 0.1);
}

#[test]
fn typed_curve_is_a_source() {
    let mut p = flat(10.0, 6.0);
    p.curves.push(Curve { id: "C".into(), name: "seam".into(), points: [(0.0, 2.0), (4.0, 2.0), (10.0, 2.0)].map(|(x, y)| CurvePoint { x, y, z: None }).to_vec() });
    let seam = Offset { source: Source::Curve { id: "C".into() }, distance: 1.5, side: 1, extend: true };
    let got = one(p, Method::Offsets { offsets: vec![seam, offset(["0", "3"], 7.0, -1)], near: None });
    assert_eq!(got.status, Status::Ok, "{:?}", got.messages);
    assert!(dist(got.at.unwrap().xyz, [7.0, 3.5, 0.0]) < 1e-6);
}

#[test]
fn two_layers_over_one_xy() {
    // A folded channel: floor, wall, roof.
    let p = project(
        &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 6.0, 0.0], [0.0, 6.0, 0.0], [10.0, 0.0, 2.0], [10.0, 6.0, 2.0], [0.0, 0.0, 2.0], [0.0, 6.0, 2.0]],
        &[&[0, 1, 2, 3], &[1, 4, 5, 2], &[4, 6, 7, 5]],
    );
    let top = one(p.clone(), Method::Xy { x: 5.0, y: 3.0, z_near: None });
    assert!((top.at.as_ref().unwrap().xyz[2] - 2.0).abs() < 1e-9 && top.candidates.len() == 1, "{top:?}");
    let low = one(p.clone(), Method::Xy { x: 5.0, y: 3.0, z_near: Some(0.1) });
    assert!(low.at.unwrap().xyz[2].abs() < 1e-9);
    // 15 along the surface from the floor's left edge: 10 across the floor, 2 up the wall, 3 back along the roof.
    let far = [1, -1].into_iter().map(|side| one(p.clone(), Method::Offsets { offsets: vec![offset(["0", "3"], 15.0, side), offset(["0", "1"], 2.0, 1)], near: None })).find(|g| g.status == Status::Ok);
    let far = far.expect("reached the roof");
    assert!(dist(far.at.as_ref().unwrap().xyz, [7.0, 2.0, 2.0]) < 1e-6, "{:?}", far.at);
}

#[test]
fn offsets_that_cannot_cross_say_why() {
    let got = one(flat(10.0, 6.0), Method::Offsets { offsets: vec![offset(["0", "1"], 2.0, 1), offset(["3", "2"], 1.0, -1)], near: None });
    assert_eq!(got.status, Status::None);
    assert!(got.messages[0].contains("alongside") || got.messages[0].contains("do not cross"), "{:?}", got.messages);
}

#[test]
fn model_errors_block_every_point() {
    let mut p = flat(10.0, 6.0);
    p.nodes[2].z = None;
    let got = one(p, Method::Xy { x: 1.0, y: 1.0, z_near: None });
    assert_eq!(got.status, Status::Blocked);
}

/// A flat strip whose first top edge is an arc. Carried straight on past node 2 the line must leave along the
/// arc's true tangent there, not along the last chord of the mesh.
#[test]
fn a_curved_edge_is_carried_on_along_its_true_tangent() {
    let mut p = project(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0], [20.0, 0.0, 0.0], [20.0, 10.0, 0.0]], &[&[0, 1, 2, 3], &[1, 4, 5, 2]]);
    p.edges.push(Edge { a: "3".into(), b: "2".into(), kind: EdgeKind::Arc, through: vec![[5.0, 11.0, 0.0]] });
    let cut = Offset { source: Source::Cut { axis: 0, value: 16.0 }, distance: 0.0, side: 1, extend: true };
    let got = one(p, Method::Offsets { offsets: vec![offset(["3", "2"], 2.0, -1), cut], near: None });
    // Radius 13 about (5, -2): at (10, 10) the arc heads along (12, -5) / 13.
    let y = 10.0 - 6.0 * 5.0 / 12.0 - 2.0 * 13.0 / 12.0;
    assert!(dist(got.at.as_ref().unwrap().xyz, [16.0, y, 0.0]) < 1e-4, "{:?} {:?}", got.at, got.messages);
}
