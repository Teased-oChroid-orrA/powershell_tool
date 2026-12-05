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
