//! Import, export, unit conversion, revision comparison and the request interface.

use serde_json::{json, Value};
use taper_surface::api::{sample, Session};
use taper_surface::io;
use taper_surface::project::*;
use taper_surface::revision::compare;
use taper_surface::solve::{self, Status};

fn ask(s: &mut Session, request: Value) -> Value {
    serde_json::from_str(&s.handle(&request.to_string())).unwrap()
}

#[test]
fn excel_paste_and_csv_are_read() {
    let mut errors = Vec::new();
    let nodes = io::parse_nodes("\u{feff}ID\tX\tY\tZ\n1\t0\t0\t1.5\n\n2, 3.5, -1e1, 0\n", &mut errors);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(nodes, vec![Node::new("1", 0.0, 0.0, 1.5), Node::new("2", 3.5, -10.0, 0.0)]);
    let patches = io::parse_patches("ID,N1,N2,N3,N4\nP1,1,2,3,4\nP2;1;2;3;\n", &mut errors);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(patches.iter().map(|p| p.nodes.len()).collect::<Vec<_>>(), vec![4, 3]);
    let curve = io::parse_curve("x,y,z\n1,2\n3,4,5", &mut errors);
    assert_eq!((curve.len(), curve[1].z), (2, Some(5.0)));
}

#[test]
fn bad_rows_are_reported_by_line() {
    let mut errors = Vec::new();
    io::parse_nodes("1,0,0,0\n2,abc,0,0\n1,5,5,5\n3,1,2\nx,nan,0,0", &mut errors);
    assert_eq!(errors.iter().map(|e| e.line).collect::<Vec<_>>(), vec![2, 3, 4, 5], "{errors:?}");
}

#[test]
fn the_sample_solves_cleanly() {
    let p = sample();
    let report = solve::project(&p);
    for s in &report.points {
        assert!(matches!(s.status, Status::Ok | Status::Extrapolated), "{}: {:?}", s.id, s.messages);
        assert!(s.accurate, "{}: {:?}", s.id, s.messages);
    }
    assert!(report.points[2].row.len() > 4);
}

#[test]
fn units_convert_and_come_back() {
    let p = sample();
    let mm = io::convert(&p, Unit::Mm);
    assert!((mm.nodes[3].x.unwrap() - 24.0 * 25.4).abs() < 1e-9);
    let (a, b) = (solve::project(&p), solve::project(&mm));
    for (a, b) in a.points.iter().zip(&b.points) {
        if let (Some(a), Some(b)) = (&a.at, &b.at) {
            for k in 0..3 {
                assert!((a.xyz[k] * 25.4 - b.xyz[k]).abs() < 0.01, "{:?} {:?}", a.xyz, b.xyz);
            }
        }
    }
    let back = io::convert(&mm, Unit::In);
    assert!((back.settings.margin - p.settings.margin).abs() < 1e-12);
}

#[test]
fn export_flags_unsolved_points_and_defuses_formulas() {
    let mut p = sample();
    p.points = vec![
        Point { id: "A".into(), name: "=HYPERLINK(\"x\")".into(), show: true, method: Method::Xy { x: 500.0, y: 0.0, z_near: None } },
        Point { id: "B".into(), name: "edge, near".into(), show: true, method: Method::Xy { x: 1.0, y: 1.0, z_near: None } },
    ];
    let csv = io::export_csv(&p, &solve::project(&p).points, io::Export::default());
    let lines: Vec<&str> = csv.lines().collect();
    assert!(lines[1].starts_with("A,\"'=HYPERLINK(\"\"x\"\")\",,,,NO POINT"), "{}", lines[1]);
    assert!(lines[2].starts_with("B,\"edge, near\",1.0000,1.0000,"), "{}", lines[2]);
}

#[test]
fn a_moved_node_moves_the_points_over_it() {
    let new = sample();
    let mut old = new.clone();
    old.revision = "0".into();
    old.nodes[1].z = Some(1.05);
    old.nodes.push(Node::new("999", 0.0, 0.0, 0.0));
    let c = compare(&old, &new);
    assert_eq!(c.nodes.iter().map(|n| (n.id.as_str(), n.kind)).collect::<Vec<_>>(), vec![("102", "moved"), ("999", "removed")]);
    assert!((c.nodes[0].moved.unwrap() - 0.1).abs() < 1e-12);
    // The old file has an unused node, which is only a warning, so its points still solve.
    let probe = c.points.iter().find(|p| p.id == "PT4").unwrap();
    assert!(probe.moved.unwrap() > 1e-3, "{probe:?}");
    assert!(c.points.iter().any(|p| p.id.starts_with("PT3.")));
}

#[test]
fn requests_are_answered() {
    let mut s = Session::default();
    let p = ask(&mut s, json!({"op": "sample"}))["project"].clone();
    let load = ask(&mut s, json!({"op": "load", "project": p}));
    assert_eq!(load["ok"], true, "{load}");
    assert_eq!(load["surface"]["pos"].as_array().unwrap().len(), 9 * load["surface"]["ext"].as_array().unwrap().len());
    let solved = ask(&mut s, json!({"op": "solve", "project": p, "point": p["points"][0]}));
    assert_eq!(solved["result"]["status"], "ok", "{solved}");
    let sides = ask(&mut s, json!({"op": "source", "project": p, "offset": p["points"][0]["offsets"][0]}));
    assert_eq!(sides["sides"][0][1], "toward +Y", "{sides}");
    let section = ask(&mut s, json!({"op": "section", "project": p, "a": [0.0, 2.0], "b": [24.0, 2.0]}));
    assert_eq!(section["samples"].as_array().unwrap().len(), 241);
    let export = ask(&mut s, json!({"op": "export", "project": p}));
    assert!(export["csv"].as_str().unwrap().contains("PT3.1"));
    let imported = ask(&mut s, json!({"op": "import", "project": p, "unit": "mm", "mode": "merge", "nodes": "101,0,0,25.4", "patches": ""}));
    assert_eq!(imported["project"]["nodes"][0]["z"], 1.0, "{imported}");
    let no_unit = ask(&mut s, json!({"op": "import", "project": p, "mode": "merge", "nodes": "101,0,0,1", "patches": ""}));
    assert_eq!(no_unit["ok"], false);
    let text = ask(&mut s, json!({"op": "format", "project": p}))["text"].clone();
    assert_eq!(ask(&mut s, json!({"op": "parse", "text": text}))["project"], p);
    assert_eq!(ask(&mut s, json!({"op": "nonsense"}))["ok"], false);
    assert!(s.handle("{").contains("\"ok\":false"));
}
