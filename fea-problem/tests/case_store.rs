//! A saved result set read back is the set that was written: every field of every result to the last bit, for linear sets
//! (superposed combinations are added up again) and elastic-plastic ones (combinations solved). A file that is damaged, cut, of
//! another version, or of another model is refused with the reason.
use fea_problem::case_set::{solve_case_set, CaseSet, Method};
use fea_problem::case_store::{decode, encode, SCHEMA};
use fea_problem::{templates, CaseCombination, Field, Load, Problem};

fn run(p: &Problem) -> CaseSet {
    solve_case_set(p, None, &|_, _, _| Ok(()), &|_| Ok(())).unwrap()
}

fn plate() -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = 0;
    p.material.yield_stress = Some(50_000.0);
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p.combinations.push({
        let mut c = CaseCombination::new("1.5 pull - pressure");
        c.set_factor(1, 1.5);
        c.set_factor(2, -1.0);
        c
    });
    p
}

fn plastic_plate() -> Problem {
    let mut p = plate();
    p.material.plastic = true;
    p.material.hardening = 2.0e5;
    p.material.yield_stress = Some(20_000.0);
    p.loads[0] = Load::Traction { edge: "right".into(), tx: 9_000.0, ty: 0.0, tz: 0.0 };
    p
}

fn same(a: &CaseSet, b: &CaseSet) {
    assert_eq!((a.entries.len(), &a.notes, &a.import), (b.entries.len(), &b.notes, &b.import));
    assert_eq!(a.problem, b.problem);
    for (i, (x, y)) in a.entries.iter().zip(&b.entries).enumerate() {
        assert_eq!((&x.name, x.kind), (&y.name, y.kind));
        match (&x.data, &y.data) {
            (Err(p), Err(q)) => assert_eq!(p, q),
            (Ok(p), Ok(q)) => {
                assert_eq!(p.method(), q.method());
                for field in [Field::VonMises, Field::Displacement, Field::MaxPrincipal, Field::EqStrain, Field::PlasticStrain] {
                    assert_eq!(p.node_values(field), q.node_values(field), "entry {i} {field:?}");
                }
                if let (Some(p), Some(q)) = (p.solved(), q.solved()) {
                    assert_eq!(p.problem, q.problem);
                    assert_eq!((&p.u, &p.nodal, &p.temperature, &p.plastic, &p.zz_eta, &p.history), (&q.u, &q.nodal, &q.temperature, &q.plastic, &q.zz_eta, &q.history));
                    assert_eq!(format!("{:?}", p.summary), format!("{:?}", q.summary));
                    assert_eq!(format!("{:?}", p.model.mesh), format!("{:?}", q.model.mesh), "mesh, materials and sets");
                }
            }
            _ => panic!("entry {i} changed between a result and a failure"),
        }
    }
}

/// The problem as the editor reads it back from a model file.
fn reread(p: &Problem) -> Problem {
    Problem::from_json(&p.to_json().unwrap()).unwrap()
}

#[test]
fn a_linear_set_reads_back_bit_for_bit_and_exports_the_same_files() {
    let p = plate();
    let set = run(&p);
    assert_eq!(set.entries.last().unwrap().data.as_ref().unwrap().method(), Method::Superposed);
    let text = encode(&set).unwrap();
    let back = decode(&text, &reread(&p), None).unwrap();
    same(&set, &back);
    let files = |s: &CaseSet| s.export_files(&Default::default()).unwrap().into_iter().map(|f| (f.name, f.text)).collect::<Vec<_>>();
    assert_eq!(files(&set), files(&back));
    // saving what was read gives the same file
    assert_eq!(encode(&back).unwrap(), text);
}

#[test]
fn an_elastic_plastic_set_keeps_its_plastic_strain_laws_and_solved_combination() {
    let mut p = plastic_plate();
    p.combinations[0] = {
        let mut c = CaseCombination::new("2 pull");
        c.set_factor(1, 2.0);
        c
    };
    let set = run(&p);
    let combo = set.entries.last().unwrap().data.as_ref().unwrap();
    assert_eq!(combo.method(), Method::Solved);
    assert!(combo.node_values(Field::PlasticStrain).iter().any(|v| *v > 0.0));
    let back = decode(&encode(&set).unwrap(), &reread(&p), None).unwrap();
    same(&set, &back);
    assert!(back.mesh().unwrap().blocks.iter().all(|b| b.plasticity.is_some()));
}

#[test]
fn a_failed_case_is_saved_with_its_reason() {
    let mut p = plate();
    p.cases[2].set_support(0, false);
    p.cases[2].set_support(1, false);
    p.combinations.clear();
    let set = run(&p);
    assert!(set.entries[2].data.is_err());
    same(&set, &decode(&encode(&set).unwrap(), &reread(&p), None).unwrap());
}

#[test]
fn the_active_case_does_not_matter_but_any_change_of_the_model_refuses_the_results() {
    let p = plate();
    let text = encode(&run(&p)).unwrap();
    let mut other = reread(&p);
    other.active_case = 2;
    assert_eq!(decode(&text, &other, None).unwrap().problem.active_case, 2);
    let edits: [fn(&mut Problem); 4] = [|p| p.thickness *= 2.0, |p| p.material.e *= 1.0 + 1e-12, |p| p.combinations[0].set_factor(1, 1.6), |p| {
        p.loads.pop();
    }];
    for edit in edits {
        let mut q = reread(&p);
        edit(&mut q);
        let why = decode(&text, &q, None).err().expect("refused");
        assert!(why.contains("different version of this model"), "{why}");
    }
}

#[test]
fn damaged_cut_newer_or_foreign_files_are_refused() {
    let p = plate();
    let text = encode(&run(&p)).unwrap();
    let why = |t: &str| decode(t, &p, None).err().expect("refused");
    assert!(why("").contains("not a saved result set"));
    assert!(why("{}\n{}\n").contains("not a saved result set"));
    assert!(why(&p.to_json().unwrap()).contains("not a saved result set"));
    assert!(why(&text[..text.len() / 2]).contains("cut short"));
    let damaged = text.replacen("\"u\":[", "\"u\":[1.0,", 1);
    assert_ne!(damaged, text);
    assert!(why(&damaged).contains("checksum"));
    let newer = text.replacen(&format!("\"schema\":{SCHEMA}"), "\"schema\":99", 1);
    assert!(why(&newer).contains("version 99"));
}

#[test]
fn results_of_an_imported_mesh_need_the_same_file_text() {
    let mut set = run(&plate());
    set.import = Some(fea_problem::case_store::import_fingerprint("mesh A"));
    let text = encode(&set).unwrap();
    let p = plate();
    assert!(decode(&text, &p, Some("mesh A")).is_ok());
    assert!(decode(&text, &p, Some("mesh B")).err().unwrap().contains("changed"));
    assert!(decode(&text, &p, None).err().unwrap().contains("cannot be read"));
}

#[test]
fn the_end_patterns_of_a_ranged_combination_are_saved_and_read_back_to_the_bit() {
    let mut p = plate();
    p.combinations.push({
        let mut c = CaseCombination::new("1.4 pull + (0..1.7) pressure");
        c.set_factor(1, 1.4);
        c.set_range(2, 0.0, 1.7);
        c
    });
    let set = run(&p);
    assert_eq!(set.entries.len(), 3 + 1 + 2, "three cases, a plain combination, two end patterns");
    let back = decode(&encode(&set).unwrap(), &p, None).unwrap();
    same(&set, &back);
    assert_eq!(back.entries[5].data.as_ref().unwrap().method(), Method::Superposed);
    // a model whose range changed is a different model: the results are refused
    let mut other = p.clone();
    other.combinations[1].set_range(2, 0.0, 1.5);
    assert!(decode(&encode(&set).unwrap(), &other, None).err().unwrap().contains("different version"));
}
