//! Load allowables by failure mode for a pin or fastener in a hole near a free edge: the table the Plate Edge
//! Workbench shows. Every row is the pin load (lbf) at which ONE mode reaches its criterion, so the lowest row is the
//! mode that governs and no number is a margin in disguise.
//!
//! Plate rows: bearing onset (`Fbry` at the actual e/D, the 2 % offset definition) and bearing ultimate (`Fbru`) from the
//! handbook tables, shear-out (the classical two inclined planes, charged with the fit pressure), tear-out (the
//! ligament in hoop tension against `Ftu`, from the elastic stress field), first yield (peak elastic von Mises, and the
//! contact FE's), and the contact FE's collapse load. Pin rows: shear, bearing and bending of the pin itself.
//!
//! Nothing here is new mechanics: the elastic field and contact FE are the [`crate::models`] the Bushing window uses,
//! asked one mode at a time by [`crate::runner::mode_capacities`]. What is new is the closed forms below and the fit
//! pressure of a solid pin pressed into the plate.
//!
//! A row that cannot be computed carries the reason (`why`), never a guess: a bolt library gives no yield strength, a
//! material without a tabulated `Fbry` has no bearing onset.
//!
//! Units: inches, pounds-force, psi at the boundary. Inside, [`analyse`] works dimensionless ([`crate::scale`]): lengths in
//! hole diameters, stresses in the plate's modulus, so the hole has diameter 1 and the plate modulus 1, and the loads, the
//! fit pressure and the shear planes are converted only on the way out. Nothing in the unit-space solve can depend on the
//! units the case was typed in (`tests/modes.rs` scales a case in lengths and in moduli and checks every row).

use crate::analytic::AnalyticField;
use crate::estimate::{prepare, BoreFit, EstimateInput, EstimateOptions, LoadCase, PIN_CORE};
use crate::models::default_models;
use crate::runner::mode_capacities;
use crate::scale::Scale;
use crate::shear::{scan, ShearPlane, ShearScan};
use crate::types::{BushingSpec, Geometry, Mode, Strengths};
use mechanics_core::materials::fbru_at_edge_ratio;

/// The pin or fastener.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinSpec {
    /// Nominal diameter of the shank, in. The hole diameter is this minus the diametral interference.
    pub dia: f64,
    pub e: f64,
    pub nu: f64,
    pub ftu: f64,
    /// Ultimate shear strength (the specification rating for a bolt).
    pub fsu: f64,
    /// Tensile yield: the pin bending row needs it. `None` (a bolt's specification gives none) leaves the row unavailable.
    pub fty: Option<f64>,
    /// Bearing ultimate of the pin material on `D t`: `None` leaves the pin bearing row unavailable.
    pub fbru: Option<f64>,
    /// Shear planes carrying the load: 1 (single shear) or 2 (double shear).
    pub planes: u8,
    /// Distance between the bearing resultants of the load transfer (clevis span for double shear, the mean of the two
    /// plate thicknesses for single shear), in. Sets the pin's bending moment.
    pub span: f64,
}

/// Everything the table needs.
#[derive(Debug, Clone, PartialEq)]
pub struct ModesInput {
    /// Hole diameter, in.
    pub bore_dia: f64,
    /// Hole centre to the free edge.
    pub edge: f64,
    pub thickness: f64,
    pub plate: Strengths,
    /// `Fbry` at e/D = 2.0 and 1.5 (psi, `0` = not tabulated): the bearing yield, which the stress rows cannot supply.
    pub fbry: f64,
    pub fbry_e15: f64,
    pub pin: PinSpec,
    /// Diametral interference, in: positive presses the pin in (the hole is smaller), zero is line to line, negative is a
    /// clearance. The pin diameter is `bore_dia + delta`.
    pub delta: f64,
    /// Contact pressure of a custom fit (psi); `None` takes it from `delta`.
    pub custom_pressure: Option<f64>,
    pub friction: f64,
    /// Inclination of the classical shear-out planes, degrees.
    pub plane_angle_deg: f64,
    /// Also run the contact FE (about 3 s).
    pub deep: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Plate,
    Pin,
}

/// One failure mode and the load that reaches it by each method that can say.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeRow {
    pub id: &'static str,
    pub label: &'static str,
    pub basis: &'static str,
    pub group: Group,
    /// Closed form or table (the handbook column).
    pub handbook: Option<f64>,
    /// Elastic stress field.
    pub elastic: Option<f64>,
    /// 2D contact FE.
    pub contact: Option<f64>,
    /// Why no column has a number.
    pub why: Option<String>,
    /// Counts toward the governing mode (the first-yield and collapse rows are informational).
    pub governs: bool,
}

impl ModeRow {
    /// The lowest load any method gives, the number a design check would use.
    pub fn lowest(&self) -> Option<f64> {
        [self.handbook, self.elastic, self.contact].into_iter().flatten().min_by(|a, b| a.total_cmp(b))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModesResult {
    pub rows: Vec<ModeRow>,
    /// Contact pressure of the fit, psi.
    pub fit_pressure: f64,
    /// Index of the governing row, if any row has a finite number.
    pub governing: Option<usize>,
    /// The shear-out plane derived from the elastic field (`crate::shear`): the plane of least capacity, next to the
    /// handbook's and the tangent planes. The `shear_out` row's elastic column is its capacity. `Err` says why there is none
    /// (the row then falls back to the tangent planes).
    pub shear_scan: Result<ShearScan, String>,
    pub notes: Vec<String>,
}

/// Contact pressure of a solid pin pressed into a hole in a plate that is large against the hole, psi (Lamé: the plate's
/// radial compliance `(1 + nu) / E` and the solid pin's `(1 - nu) / E`). Zero for a clearance or line-to-line fit.
pub fn fit_pressure(bore_dia: f64, delta: f64, plate: &Strengths, pin: &PinSpec) -> f64 {
    if delta <= 0.0 || bore_dia <= 0.0 {
        return 0.0;
    }
    let a = 0.5 * bore_dia;
    (0.5 * delta) / (a * ((1.0 + plate.nu) / plate.e + (1.0 - pin.nu) / pin.e))
}

/// Whether `v` is a usable strength.
fn some(v: f64) -> Option<f64> {
    (v.is_finite() && v > 0.0).then_some(v)
}

fn validate(i: &ModesInput) -> Result<(), String> {
    let pos = |v: f64, what: &str| if v.is_finite() && v > 0.0 { Ok(()) } else { Err(format!("{what} must be positive")) };
    pos(i.bore_dia, "hole diameter")?;
    pos(i.thickness, "plate thickness")?;
    pos(i.pin.dia, "pin diameter")?;
    pos(i.plate.e, "plate modulus")?;
    pos(i.plate.sy, "plate yield strength")?;
    pos(i.plate.ftu, "plate ultimate strength")?;
    pos(i.plate.fsu, "plate shear strength")?;
    pos(i.pin.fsu, "pin shear strength")?;
    pos(i.pin.e, "pin modulus")?;
    if !i.edge.is_finite() || i.edge <= 0.5 * i.bore_dia {
        return Err("the edge distance must exceed the hole radius".into());
    }
    if !i.delta.is_finite() || !i.friction.is_finite() || i.friction < 0.0 {
        return Err("the fit and friction must be finite, friction not negative".into());
    }
    if (i.pin.dia - (i.bore_dia + i.delta)).abs() > 1e-9 * i.bore_dia {
        return Err("the pin diameter must equal the hole diameter plus the diametral interference".into());
    }
    if !(i.pin.planes == 1 || i.pin.planes == 2) {
        return Err("the pin carries its load in one or two shear planes".into());
    }
    Ok(())
}

/// The shear-out plane scan over the closed-form elastic field of the input's plate, charged with the fit pressure `p`.
fn shear_scan_of(i: &ModesInput, p: f64) -> Result<ShearScan, String> {
    let a = 0.5 * i.bore_dia;
    let reach = (3.0 * i.edge).max(10.0 * a);
    let geom = Geometry { bore_radius: a, edge: i.edge, thickness: i.thickness, plate_far: reach, plate_half_height: reach, plane_angle_deg: i.plane_angle_deg };
    let field = AnalyticField::build(a, i.edge, i.thickness, i.plate.nu)?;
    scan(&field, &geom, &i.plate, p)
}

impl PinSpec {
    fn per(&self, sc: Scale) -> PinSpec {
        PinSpec { dia: self.dia / sc.len, e: self.e / sc.stress, ftu: self.ftu / sc.stress, fsu: self.fsu / sc.stress, fty: self.fty.map(|v| v / sc.stress), fbru: self.fbru.map(|v| v / sc.stress), span: self.span / sc.len, ..*self }
    }
}

impl ModesInput {
    /// The same case in units of the hole diameter and the plate modulus.
    fn per(&self, sc: Scale) -> ModesInput {
        let s = sc.stress;
        let plate = Strengths { e: self.plate.e / s, sy: self.plate.sy / s, fsu: self.plate.fsu / s, ftu: self.plate.ftu / s, fbru: self.plate.fbru / s, fbru_e15: self.plate.fbru_e15 / s, ..self.plate };
        ModesInput { bore_dia: self.bore_dia / sc.len, edge: self.edge / sc.len, thickness: self.thickness / sc.len, plate, fbry: self.fbry / s, fbry_e15: self.fbry_e15 / s, pin: self.pin.per(sc), delta: self.delta / sc.len, custom_pressure: self.custom_pressure.map(|v| v / s), ..self.clone() }
    }
}

/// A dimensionless result in the units of the input (loads in lbf, pressures in psi, lengths in inches).
fn dimensional(mut r: ModesResult, sc: Scale) -> ModesResult {
    let (force, plane) = (sc.force(), |p: &mut ShearPlane| {
        p.length *= sc.len;
        p.edge_y *= sc.len;
        p.capacity *= sc.force();
    });
    for row in &mut r.rows {
        for v in [&mut row.handbook, &mut row.elastic, &mut row.contact].into_iter().flatten() {
            *v *= force;
        }
    }
    r.fit_pressure *= sc.stress;
    if let Ok(s) = &mut r.shear_scan {
        for p in [&mut s.best, &mut s.classical, &mut s.tangent] {
            plane(p);
        }
    }
    r
}

/// The table. Blocking (about 0.3 s, about 3 s with the contact FE): call from a worker.
pub fn analyse(i: &ModesInput) -> Result<ModesResult, String> {
    validate(i)?;
    let sc = Scale::new(i.bore_dia, i.plate.e)?;
    let mut r = dimensional(analyse_unit(&i.per(sc))?, sc);
    if i.custom_pressure.is_none() && i.delta > 0.0 {
        r.notes.push(format!("fit pressure {:.0} psi from the diametral interference {:.4} in (solid pin in a large plate)", r.fit_pressure, i.delta));
    }
    Ok(r)
}

/// Reference pin load the models' load search starts from, in units of `E D^2` (about 1000 lbf for a 1/4 in hole in
/// aluminium): a start only, the capacities are found by bracketing and bisection.
const START_LOAD: f64 = 1.0e-3;

/// [`analyse`] on a dimensionless input (`ModesInput::per`): hole diameter 1, plate modulus 1, every number a ratio.
fn analyse_unit(i: &ModesInput) -> Result<ModesResult, String> {
    let (d, t, a) = (i.bore_dia, i.thickness, 0.5 * i.bore_dia);
    let ed = i.edge / d;
    let p = i.custom_pressure.filter(|p| p.is_finite() && *p >= 0.0).unwrap_or_else(|| fit_pressure(d, i.delta, &i.plate, &i.pin));
    let notes = Vec::new();

    // The two stress-based columns from the shared models, one mode at a time.
    // The pin is the case's own pin (its modulus and Poisson ratio) whatever the fit: a ring around a rigid core of `PIN_CORE`
    // of the hole radius, line to line when there is no interference. (A line-to-line or clearance hole used to take the
    // contact FE's validation steel instead, ignoring the chosen pin material.)
    let fit = BoreFit::Bushing(BushingSpec { inner_radius: PIN_CORE * a, interference: 0.5 * i.delta.max(0.0), e: i.pin.e, nu: i.pin.nu, friction: i.friction });
    let est = EstimateInput {
        bore_radius: a,
        edge: i.edge,
        thickness: t,
        plane_angle_deg: i.plane_angle_deg,
        material: i.plate,
        fit,
        load: LoadCase::PinTowardEdge { load: START_LOAD },
        fit_pressure: p,
        fit_pressure_min: p,
        fit_pressure_max: p,
        legacy: None,
    };
    let (input, cfg) = prepare(&est, &EstimateOptions { deep: i.deep, ..Default::default() })?;
    let caps = mode_capacities(&default_models(&cfg), &input);
    let cap = |model: &str, mode: Mode| caps.iter().find(|c| c.model == model && c.mode == mode).map(|c| c.capacity_lbf);
    // The shear-out plane taken from the elastic field (the same analytic field the `analytic` column integrates).
    let shear_scan = shear_scan_of(i, p);
    let shear_elastic = shear_scan.as_ref().ok().map(|s| s.best.capacity).or_else(|| cap("analytic", Mode::ShearOut));

    // Handbook closed forms.
    let bearing = |strength: Option<f64>| strength.map(|f| f * d * t);
    let fbry_at = fbru_at_edge_ratio(i.fbry, i.fbry_e15, ed).and_then(some);
    let fbru_at = fbru_at_edge_ratio(i.plate.fbru, i.plate.fbru_e15, ed).and_then(some);
    let th = i.plane_angle_deg.to_radians();
    let shear_out = (2.0 * i.plate.fsu * t * (i.edge - a * th.cos()) - p * d * t).max(0.0);

    let no_table = |what: &str| {
        if ed < 1.5 {
            format!("no {what} for e/D {ed:.2}: the handbook tables stop at e/D 1.5, below that needs test substantiation")
        } else {
            format!("no {what} for e/D {ed:.2}: the material has no tabulated value at e/D 1.5, so the table needs e/D 2.0 or more (add the e/D 1.5 value to the material)")
        }
    };
    let mut rows = vec![
        ModeRow {
            id: "bearing_onset",
            label: "Bearing onset (yield)",
            basis: "Fbry(e/D) D t, the load at 2 % D permanent hole elongation",
            group: Group::Plate,
            handbook: bearing(fbry_at),
            elastic: None,
            contact: None,
            why: fbry_at.is_none().then(|| if i.fbry <= 0.0 { "the material has no tabulated Fbry: choose one that does or type it".to_string() } else { no_table("Fbry") }),
            governs: true,
        },
        ModeRow {
            id: "bearing_ultimate",
            label: "Bearing ultimate",
            basis: "Fbru(e/D) D t",
            group: Group::Plate,
            handbook: bearing(fbru_at),
            elastic: None,
            contact: None,
            why: fbru_at.is_none().then(|| no_table("Fbru")),
            governs: true,
        },
        ModeRow {
            id: "shear_out",
            label: "Shear-out",
            basis: "handbook: two planes parallel to the load leaving the hole at the shear-out angle, 2 Fsu t (e - a cos) less the fit's p D t; elastic field: the plane of least capacity found by scanning where it leaves the wall and how it is inclined, mean shear along it = Fsu",
            group: Group::Plate,
            handbook: Some(shear_out),
            elastic: shear_elastic,
            contact: None,
            why: None,
            governs: true,
        },
        ModeRow {
            id: "tear_out",
            label: "Tear-out (ligament tension)",
            basis: "mean hoop tension across the ligament between hole and edge = Ftu (elastic field)",
            group: Group::Plate,
            handbook: None,
            elastic: cap("analytic", Mode::Splitting),
            contact: None,
            why: None,
            governs: true,
        },
        ModeRow {
            id: "first_yield",
            label: "First yield",
            basis: "peak elastic von Mises on the hole or the free edge = Fty (informational)",
            group: Group::Plate,
            handbook: None,
            elastic: cap("analytic", Mode::FirstYield),
            contact: cap("contact", Mode::FirstYield),
            why: None,
            governs: false,
        },
        ModeRow {
            id: "collapse",
            label: "Collapse (contact FE, plane strain)",
            basis: "elastic-plastic contact FE, pin driven to 0.1 D travel (plane strain, advisory)",
            group: Group::Plate,
            handbook: None,
            elastic: None,
            contact: cap("contact", Mode::Collapse),
            why: (!i.deep).then(|| "run the contact FE (Run 2D) to get it".to_string()),
            governs: false,
        },
    ];

    // The pin itself.
    let pd = i.pin.dia;
    let shear = i.pin.planes as f64 * i.pin.fsu * std::f64::consts::PI * pd * pd / 4.0;
    let bending = i.pin.fty.and_then(some).filter(|_| i.pin.span > 0.0).map(|fty| {
        let moment_cap = fty * std::f64::consts::PI * pd.powi(3) / 32.0;
        // Uniform bearing over the span, pin simply supported at the ends (double shear): M = P L / 8; single shear: M = P L / 2.
        moment_cap / (i.pin.span * if i.pin.planes == 2 { 0.125 } else { 0.5 })
    });
    rows.push(ModeRow {
        id: "pin_shear",
        label: "Pin shear",
        basis: "planes x Fsu x pi D^2 / 4",
        group: Group::Pin,
        handbook: Some(shear),
        elastic: None,
        contact: None,
        why: None,
        governs: true,
    });
    rows.push(ModeRow {
        id: "pin_bearing",
        label: "Pin bearing",
        basis: "pin Fbru x D x t",
        group: Group::Pin,
        handbook: i.pin.fbru.and_then(some).map(|f| f * pd * t),
        elastic: None,
        contact: None,
        why: i.pin.fbru.and_then(some).is_none().then(|| "the pin has no bearing strength: choose a pin material that has one or type it".to_string()),
        governs: true,
    });
    rows.push(ModeRow {
        id: "pin_bending",
        label: "Pin bending (yield)",
        basis: "Fty pi D^3 / 32 against M = P L / 8 (double shear) or P L / 2 (single), L the span between bearing resultants",
        group: Group::Pin,
        handbook: bending,
        elastic: None,
        contact: None,
        why: bending.is_none().then(|| "needs the pin's yield strength and a span: choose a pin material or type them".to_string()),
        governs: true,
    });

    let governing = rows.iter().enumerate().filter(|(_, r)| r.governs).filter_map(|(k, r)| r.lowest().filter(|v| v.is_finite()).map(|v| (k, v))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k);
    Ok(ModesResult { rows, fit_pressure: p, governing, shear_scan, notes })
}
