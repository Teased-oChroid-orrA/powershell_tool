//! The distance engine against answers known in closed form.

mod common;

use common::*;
use taper_surface::geodesic::{solve, Source};
use taper_surface::project::Project;
use taper_surface::v3::dist;

fn square() -> Project {
    project(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 6.0, 0.0], [0.0, 6.0, 0.0]], &[&[0, 1, 2, 3]])
}

#[test]
fn flat_distance_from_a_point_is_euclidean() {
    let (m, t) = mesh(&square(), 14.0);
    for s in [[0.0, 0.0, 0.0], [3.13, 2.71, 0.0], [10.0, 3.3, 0.0]] {
        let field = solve(&m, &t, &Source::point(face_at(&m, s), s), f64::INFINITY).unwrap();
        let mut worst: f64 = 0.0;
        for f in 0..m.faces.len() {
            for b in [[0.2, 0.3, 0.5], [1.0, 0.0, 0.0], [0.45, 0.45, 0.1]] {
                let p = m.point(f, b);
                let got = field.sample(&m, f, p).expect("reached");
                worst = worst.max((got.d - dist(s, p)).abs());
            }
        }
        assert!(worst < 1e-7, "source {s:?}: worst error {worst}");
    }
}

#[test]
fn distance_bends_around_an_inward_corner() {
    // An L: three unit-ish squares.
    let p = project(
        &[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [8.0, 0.0, 0.0], [0.0, 4.0, 0.0], [4.0, 4.0, 0.0], [8.0, 4.0, 0.0], [0.0, 8.0, 0.0], [4.0, 8.0, 0.0]],
        &[&[0, 1, 4, 3], &[1, 2, 5, 4], &[3, 4, 7, 6]],
    );
    let (m, t) = mesh(&p, 30.0);
    let (s, q) = ([7.5, 3.0, 0.0], [3.0, 7.5, 0.0]);
    let field = solve(&m, &t, &Source::point(face_at(&m, s), s), f64::INFINITY).unwrap();
    let corner = [4.0, 4.0, 0.0];
    let want = dist(s, corner) + dist(corner, q);
    let got = field.sample(&m, face_at(&m, q), q).unwrap().d;
    assert!((got - want).abs() < 1e-7, "got {got}, want {want}");
    let path = field.path(&m, face_at(&m, q), q);
    let length: f64 = path.windows(2).map(|w| dist(w[0].0, w[1].0)).sum();
    assert!((length - want).abs() < 1e-6, "path length {length}, want {want}");
}

#[test]
fn distance_runs_over_the_faces_of_a_box() {
    let c = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]];
    let p = project(&c, &[&[0, 3, 2, 1], &[4, 5, 6, 7], &[0, 1, 5, 4], &[1, 2, 6, 5], &[2, 3, 7, 6], &[3, 0, 4, 7]]);
    let (m, t) = mesh(&p, 12.0);
    let from = m.node_vertex[0].unwrap();
    let f = t.around(from as usize)[0].0 as usize;
    let field = solve(&m, &t, &Source::point(f, c[0]), f64::INFINITY).unwrap();
    let got = field.at_vertex(m.node_vertex[6].unwrap() as usize).0;
    assert!((got - 5f64.sqrt()).abs() < 1e-7, "opposite corner: {got}");
    let (bottom, top) = ([0.5, 0.5, 0.0], [0.5, 0.5, 1.0]);
    let field = solve(&m, &t, &Source::point(face_at(&m, bottom), bottom), f64::INFINITY).unwrap();
    let got = field.sample(&m, face_at(&m, top), top).unwrap().d;
    assert!((got - 2.0).abs() < 1e-7, "opposite face centres: {got}");
}

#[test]
fn flat_distance_from_a_line_has_both_sides() {
    let p = square();
    let (m, t) = mesh(&p, 14.0);
    // The bottom edge as a source, in mesh pieces.
    let pieces = run(&m, 0, 1);
    let field = solve(&m, &t, &Source { pieces }, f64::INFINITY).unwrap();
    let mut worst: f64 = 0.0;
    for f in 0..m.faces.len() {
        let c = m.point(f, [1.0 / 3.0; 3]);
        let s = field.sample(&m, f, c).expect("reached");
        worst = worst.max((s.d - c[1]).abs());
        assert_eq!(s.side, 1, "everything is left of the bottom edge walked along +X, at {c:?}");
    }
    assert!(worst < 1e-7, "worst error {worst}");
}

#[test]
fn folded_sheet_unfolds() {
    // Two 5 x 6 plates at right angles.
    let p = project(&[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [5.0, 6.0, 0.0], [0.0, 6.0, 0.0], [5.0, 0.0, 5.0], [5.0, 6.0, 5.0]], &[&[0, 1, 2, 3], &[1, 4, 5, 2]]);
    let (m, t) = mesh(&p, 14.0);
    let (s, q) = ([1.0, 1.0, 0.0], [5.0, 5.0, 3.0]);
    let field = solve(&m, &t, &Source::point(face_at(&m, s), s), f64::INFINITY).unwrap();
    let want = (4.0f64 + 3.0).hypot(4.0);
    let got = field.sample(&m, face_at(&m, q), q).unwrap().d;
    assert!((got - want).abs() < 1e-7, "got {got}, want {want}");
}
