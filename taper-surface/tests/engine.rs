//! Distance engine, mesh and model on shapes beyond the flat closed forms.

mod common;

use common::*;
use std::collections::{BinaryHeap, HashMap};
use taper_surface::check::{check, has_errors, Fix, Severity};
use taper_surface::geodesic::{solve, Source};
use taper_surface::mesh::{key, Mesh, Options};
use taper_surface::project::{Edge, EdgeKind, Node, Project, Rule};
use taper_surface::topology::Topology;
use taper_surface::v3::*;

/// Shortest paths over a graph of `k` extra points per mesh edge, every pair on a face joined. Never shorter than
/// the exact surface distance.
fn dijkstra(m: &Mesh, from: u32, k: usize) -> Vec<f64> {
    let mut pts = m.verts.clone();
    let mut on_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); pts.len()];
    for f in &m.faces {
        let mut ring: Vec<usize> = f.v.iter().map(|&v| v as usize).collect();
        for i in 0..3 {
            let e = key(f.v[i], f.v[(i + 1) % 3]);
            let ids = on_edge.entry(e).or_insert_with(|| {
                (1..=k)
                    .map(|j| {
                        pts.push(lerp(m.verts[e.0 as usize], m.verts[e.1 as usize], j as f64 / (k + 1) as f64));
                        adj.push(Vec::new());
                        pts.len() - 1
                    })
                    .collect()
            });
            ring.extend_from_slice(ids);
        }
        for (a, &i) in ring.iter().enumerate() {
            for &j in &ring[a + 1..] {
                let d = dist(pts[i], pts[j]);
                adj[i].push((j, d));
                adj[j].push((i, d));
            }
        }
    }
    let mut best = vec![f64::INFINITY; pts.len()];
    let mut heap = BinaryHeap::new();
    best[from as usize] = 0.0;
    heap.push((std::cmp::Reverse(0u64), from as usize));
    while let Some((std::cmp::Reverse(bits), i)) = heap.pop() {
        if f64::from_bits(bits) > best[i] {
            continue;
        }
        for &(j, d) in &adj[i] {
            let next = best[i] + d;
            if next < best[j] {
                best[j] = next;
                heap.push((std::cmp::Reverse(next.to_bits()), j));
            }
        }
    }
    best.truncate(m.verts.len());
    best
}

fn against_dijkstra(p: &Project, divisions: f64, froms: &[usize]) {
    let (m, t) = mesh(p, divisions);
    for &node in froms {
        let v = m.node_vertex[node].unwrap();
        let f = t.around(v as usize)[0].0 as usize;
        let field = solve(&m, &t, &Source::point(f, m.verts[v as usize]), f64::INFINITY).unwrap();
        let graph = dijkstra(&m, v, 9);
        let (mut over, mut under) = (0.0f64, 0.0f64);
        for (u, &g) in graph.iter().enumerate() {
            let d = field.at_vertex(u).0;
            assert!(d.is_finite(), "vertex {u} not reached");
            over = over.max(d - g);
            under = under.max((g - d) / g.max(1.0));
        }
        assert!(over < 1e-7, "from node {node}: engine longer than a graph path by {over}");
        assert!(under < 0.006, "from node {node}: engine shorter than the graph by {under} (relative)");
    }
}

/// A 3 x 3 node grid with the given heights.
fn grid(z: [f64; 9]) -> Project {
    let nodes: Vec<[f64; 3]> = (0..9).map(|i| [5.0 * (i % 3) as f64, 4.0 * (i / 3) as f64, z[i]]).collect();
    project(&nodes, &[&[0, 1, 4, 3], &[1, 2, 5, 4], &[3, 4, 7, 6], &[4, 5, 8, 7]])
}

#[test]
fn saddle_surface_matches_a_dense_graph() {
    against_dijkstra(&grid([2.0, 0.0, 2.0, -1.5, 0.5, -1.5, 2.0, 0.0, 2.0]), 18.0, &[0, 4, 5]);
}

#[test]
fn bumpy_surface_matches_a_dense_graph() {
    against_dijkstra(&grid([0.0, 3.0, -2.0, 2.5, -3.0, 1.0, -1.0, 2.0, 0.5]), 16.0, &[0, 4, 7]);
}

#[test]
fn three_faces_on_an_edge_match_a_dense_graph() {
    // Two plates in a row with a fin standing on their common edge.
    let p = project(
        &[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 6.0, 0.0], [5.0, 6.0, 0.0], [10.0, 6.0, 0.0], [5.0, 0.0, 4.0], [5.0, 6.0, 4.0]],
        &[&[0, 1, 4, 3], &[1, 2, 5, 4], &[1, 6, 7, 4]],
    );
    against_dijkstra(&p, 12.0, &[0, 6]);
}

/// Half a cylinder of radius `r` about the Z axis in two quarter patches with arc edges.
fn cylinder(r: f64, length: f64) -> Project {
    let at = |deg: f64, z: f64| [r * deg.to_radians().cos(), r * deg.to_radians().sin(), z];
    let mut p = project(&[at(0.0, 0.0), at(90.0, 0.0), at(180.0, 0.0), at(0.0, length), at(90.0, length), at(180.0, length)], &[&[0, 1, 4, 3], &[1, 2, 5, 4]]);
    for (a, b, deg, z) in [(0, 1, 45.0, 0.0), (1, 2, 135.0, 0.0), (3, 4, 45.0, length), (4, 5, 135.0, length)] {
        p.edges.push(Edge { a: a.to_string(), b: b.to_string(), kind: EdgeKind::Arc, through: vec![at(deg, z)] });
    }
    p
}

#[test]
fn cylinder_distance_converges_to_the_helix() {
    let (r, length) = (4.0, 9.0);
    let p = cylinder(r, length);
    assert!(!has_errors(&check(&p)), "{:?}", check(&p));
    let want = (r * std::f64::consts::PI).hypot(length);
    let error = |divisions: f64| {
        let (m, t) = mesh(&p, divisions);
        for v in &m.verts {
            assert!((v[0].hypot(v[1]) - r).abs() < 1e-9, "vertex off the cylinder: {v:?}");
        }
        let from = m.node_vertex[0].unwrap();
        let f = t.around(from as usize)[0].0 as usize;
        let field = solve(&m, &t, &Source::point(f, m.verts[from as usize]), f64::INFINITY).unwrap();
        (field.at_vertex(m.node_vertex[5].unwrap() as usize).0 - want).abs()
    };
    let (coarse, fine) = (error(20.0), error(60.0));
    assert!(fine < coarse / 3.0, "not converging: {coarse} then {fine}");
    assert!(fine < 2e-3, "error {fine}");
}

#[test]
fn line_with_a_corner_has_distance_and_side_everywhere() {
    let p = grid([0.0; 9]);
    let (m, t) = mesh(&p, 18.0);
    // Along the bottom middle from node 1 up to node 4, then left to node 3.
    let source = Source { pieces: [(1, 4), (4, 3)].into_iter().flat_map(|(a, b)| run(&m, a, b)).collect() };
    let field = solve(&m, &t, &source, f64::INFINITY).unwrap();
    let line = [[5.0, 0.0, 0.0], [5.0, 4.0, 0.0], [0.0, 4.0, 0.0]];
    for f in 0..m.faces.len() {
        for b in [[1.0 / 3.0; 3], [0.6, 0.2, 0.2], [0.1, 0.8, 0.1]] {
            let q = m.point(f, b);
            let want = segment_distance(q, line[0], line[1]).min(segment_distance(q, line[1], line[2]));
            let s = field.sample(&m, f, q).expect("reached");
            assert!((s.d - want).abs() < 1e-7, "at {q:?}: {} for {want}", s.d);
            if want > 1e-3 {
                // Walking +Y then -X, the left is the lower-left quarter.
                let inside = q[0] < 5.0 && q[1] < 4.0;
                let beyond_end = (q[1] < 0.0 && q[0] < 5.0) || (q[0] < 0.0 && q[1] < 4.0);
                if !beyond_end {
                    assert_eq!(s.side, if inside { 1 } else { -1 }, "side at {q:?}");
                }
            }
            let path = field.path(&m, f, q);
            let length: f64 = path.windows(2).map(|w| dist(w[0].0, w[1].0)).sum();
            assert!((length - s.d).abs() < 1e-6, "path {length} for {} at {q:?}", s.d);
        }
    }
}

/// Every edge has at most two faces on a manifold sheet, and the open edges have the expected total length (a
/// hanging node would open an interior edge).
fn open_length(m: &Mesh) -> f64 {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
    for f in &m.faces {
        for k in 0..3 {
            *uses.entry(key(f.v[k], f.v[(k + 1) % 3])).or_default() += 1;
        }
    }
    assert!(uses.values().all(|&n| n <= 2), "an edge has more than two faces");
    uses.iter().filter(|(_, &n)| n == 1).map(|(e, _)| dist(m.verts[e.0 as usize], m.verts[e.1 as usize])).sum()
}

fn area(m: &Mesh) -> f64 {
    (0..m.faces.len()).map(|f| m.area(f)).sum()
}

#[test]
fn refinement_stays_conforming_and_exact() {
    let p = grid([0.0; 9]);
    let (mut m, _) = mesh(&p, 8.0);
    let (perimeter, whole, faces) = (open_length(&m), area(&m), m.faces.len());
    assert!((perimeter - 36.0).abs() < 1e-9);
    for round in 0..4 {
        let marked: Vec<usize> = (round..m.faces.len()).step_by(7).collect();
        m.refine(&marked);
        assert!((open_length(&m) - perimeter).abs() < 1e-9, "round {round} opened a seam");
        assert!((area(&m) - whole).abs() < 1e-9);
    }
    assert!(m.faces.len() > faces * 2);
    assert_eq!(m.edge_run(0, 1).map(|r| m.verts[*r.last().unwrap() as usize]), Some([5.0, 0.0, 0.0]));
    let t = Topology::new(&m);
    let s = [1.3, 0.7, 0.0];
    let field = solve(&m, &t, &Source::point(face_at(&m, s), s), f64::INFINITY).unwrap();
    for f in 0..m.faces.len() {
        let q = m.point(f, [1.0 / 3.0; 3]);
        assert!((field.sample(&m, f, q).expect("reached").d - dist(s, q)).abs() < 1e-7, "at {q:?}");
    }
}

#[test]
fn refinement_of_a_curved_surface_keeps_vertices_on_it() {
    let p = cylinder(4.0, 9.0);
    let (mut m, _) = mesh(&p, 10.0);
    m.refine(&(0..m.faces.len()).step_by(3).collect::<Vec<_>>());
    for v in &m.verts {
        assert!((v[0].hypot(v[1]) - 4.0).abs() < 1e-9, "{v:?}");
    }
    open_length(&m);
}

#[test]
fn continuation_of_a_tapered_plane_stays_on_the_plane() {
    // One plane z = 0.1 x + 0.05 y made of a quad and two triangles.
    let z = |x: f64, y: f64| [x, y, 0.1 * x + 0.05 * y];
    let p = project(&[z(0.0, 0.0), z(6.0, 0.0), z(6.0, 5.0), z(0.0, 5.0), z(10.0, 0.0), z(10.0, 5.0)], &[&[0, 1, 2, 3], &[1, 4, 2], &[4, 5, 2]]);
    let m = Mesh::build(&p, Options { divisions: 14.0, margin: 2.0, max_faces: 20_000 }).unwrap();
    for v in &m.verts {
        assert!((v[2] - 0.1 * v[0] - 0.05 * v[1]).abs() < 1e-8, "off the plane: {v:?}");
    }
    assert!(m.faces.iter().any(|f| f.ext) && !m.one_sided);
    open_length(&m);
    let (lo_x, hi_x) = m.verts.iter().fold((0.0f64, 0.0f64), |a, v| (a.0.min(v[0]), a.1.max(v[0])));
    assert!(lo_x < -1.8 && hi_x > 11.8, "continued from {lo_x} to {hi_x}");
    // The continuation covers a rounded-off rectangle without holes: every probe lies on a face.
    for probe in [[-1.0, -1.0], [11.0, 6.0], [3.0, -1.5], [11.5, 2.0], [8.0, 6.5], [-1.2, 5.8]] {
        let q = z(probe[0], probe[1]);
        let f = face_at(&m, q);
        assert!(off(&m, f, q) < 1e-6, "hole at {probe:?}");
    }
}

#[test]
fn curved_edge_shapes_the_patch() {
    let mut p = project(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 6.0, 0.0], [0.0, 6.0, 0.0]], &[&[0, 1, 2, 3]]);
    // Typed from node 1 back to node 0: a spline lifted in the middle.
    p.edges.push(Edge { a: "1".into(), b: "0".into(), kind: EdgeKind::Spline, through: vec![[7.5, 0.0, 0.75], [5.0, 0.0, 1.0], [2.5, 0.0, 0.75]] });
    assert!(!has_errors(&check(&p)));
    let (m, _) = mesh(&p, 20.0);
    let run = m.edge_run(0, 1).unwrap();
    let top = run.iter().map(|&v| m.verts[v as usize][2]).fold(0.0, f64::max);
    assert!((top - 1.0).abs() < 0.02, "crest {top}");
    assert!(run.windows(2).all(|w| m.verts[w[0] as usize][0] < m.verts[w[1] as usize][0]), "edge walked the wrong way");
    // Halfway across, the blend carries half the lift.
    let mid = m.geos[0].eval(0.5, 0.5);
    assert!((mid[2] - 0.5).abs() < 1e-9, "{mid:?}");
}

#[test]
fn curved_triangle_edge_is_followed() {
    let mut p = project(&[[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [0.0, 6.0, 0.0]], &[&[0, 1, 2]]);
    p.edges.push(Edge { a: "1".into(), b: "2".into(), kind: EdgeKind::Arc, through: vec![[3.0, 3.0, 1.0]] });
    let (m, _) = mesh(&p, 16.0);
    let run = m.edge_run(1, 2).unwrap();
    let top = run.iter().map(|&v| m.verts[v as usize][2]).fold(0.0, f64::max);
    assert!((top - 1.0).abs() < 0.02, "crest {top}");
    for e in [(0, 1), (0, 2)] {
        assert!(m.edge_run(e.0, e.1).unwrap().iter().all(|&v| m.verts[v as usize][2].abs() < 1e-12));
    }
}

#[test]
fn split_quads_follow_their_diagonal() {
    for (rule, centre) in [(Rule::Split13, 0.0), (Rule::Split24, 1.0), (Rule::Ruled, 0.5)] {
        let mut p = project(&[[0.0, 0.0, 0.0], [4.0, 0.0, 1.0], [4.0, 4.0, 0.0], [0.0, 4.0, 1.0]], &[&[0, 1, 2, 3]]);
        p.patches[0].rule = rule;
        let (m, t) = mesh(&p, 14.0);
        let f = face_at(&m, [2.0, 2.0, centre]);
        // The ruled sheet is curved, so its triangles stand a little off it; ask the exact surface there.
        if rule == Rule::Ruled {
            assert!(dist(m.geos[0].eval(0.5, 0.5), [2.0, 2.0, centre]) < 1e-9);
        } else {
            assert!(off(&m, f, [2.0, 2.0, centre]) < 1e-9, "{rule:?} centre is not at {centre}");
        }
        let corner = m.node_vertex[0].unwrap() as usize;
        let field = solve(&m, &t, &Source::point(t.around(corner)[0].0 as usize, m.verts[corner]), f64::INFINITY).unwrap();
        assert!((0..m.verts.len()).all(|v| field.at_vertex(v).0.is_finite()), "{rule:?} left a seam");
    }
}

#[test]
fn checks_find_the_mistakes_and_offer_safe_repairs() {
    let mut p = project(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 6.0, 0.0], [0.0, 6.0, 0.0]], &[&[0, 1, 3, 2]]);
    p.nodes.push(Node::new("9", 5.0, 9.0, 0.0));
    let issues = check(&p);
    let reorder = issues.iter().find_map(|i| match &i.fix {
        Some(Fix::Reorder { nodes, .. }) => Some(nodes.clone()),
        _ => None,
    });
    p.patches[0].nodes = reorder.expect("a crossed quad gets a reorder fix");
    let issues = check(&p);
    assert!(!has_errors(&issues), "{issues:?}");
    assert!(issues.iter().any(|i| i.severity == Severity::Warning && i.fix == Some(Fix::DeleteNode { node: 4 })));

    // A node on an open edge is a seam.
    p.nodes.push(Node::new("h", 10.0, 3.0, 0.0));
    p.nodes.push(Node::new("o", 12.0, 3.0, 0.0));
    p.patches.push(taper_surface::project::Patch { id: "T".into(), nodes: vec!["h".into(), "o".into(), "9".into()], rule: Rule::Ruled });
    assert!(check(&p).iter().any(|i| i.severity == Severity::Error && i.title.contains("sits on edge")));

    p.nodes[0].z = None;
    p.nodes[1].id = "0".into();
    let titles: Vec<String> = check(&p).into_iter().map(|i| i.title).collect();
    assert!(titles.iter().any(|t| t.contains("missing coordinate")) && titles.iter().any(|t| t.contains("Duplicate node ID")), "{titles:?}");
}

#[test]
fn warped_quad_is_reported_in_either_unit() {
    let mut p = project(&[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 4.0, 0.01], [0.0, 4.0, 0.0]], &[&[0, 1, 2, 3]]);
    assert!(check(&p).iter().any(|i| i.title.contains("warped")));
    p.unit = taper_surface::project::Unit::Mm;
    assert!(check(&p).iter().any(|i| i.title.contains("warped")));
    p.nodes[2].z = Some(0.00001);
    assert!(!check(&p).iter().any(|i| i.title.contains("warped")));
}

#[test]
fn project_survives_a_round_trip() {
    let mut p = cylinder(4.0, 9.0);
    p.name = "fitting".into();
    p.points.push(taper_surface::project::Point {
        id: "P1".into(),
        name: "row".into(),
        show: true,
        method: taper_surface::project::Method::Row(taper_surface::project::RowSpec {
            offset: taper_surface::project::Offset { source: taper_surface::project::Source::Cut { axis: 2, value: 1.0 }, distance: 0.5, side: -1, extend: false },
            pitch: Some(1.5),
            count: 0,
            start_margin: 0.25,
            end_margin: 0.0,
            reverse: true,
            near: None,
        }),
    });
    let back = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(back.points, p.points);
    assert_eq!(back.edges, p.edges);
    assert_eq!(back.nodes, p.nodes);
    assert!(Project::from_json("{\"schema\": 99}").is_err());
    assert!(Project::from_json("nonsense").is_err());
}
