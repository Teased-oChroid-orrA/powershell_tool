//! The saved project: what the user typed or imported. Everything else is derived from it.
//!
//! Lengths are stored in the project's own units; the solver is scale free, so the unit only labels numbers.

use serde::{Deserialize, Serialize};

pub const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    In,
    Mm,
}

impl Unit {
    pub fn name(self) -> &'static str {
        match self {
            Unit::In => "in",
            Unit::Mm => "mm",
        }
    }
    /// Millimetres in one of this unit.
    pub fn mm(self) -> f64 {
        match self {
            Unit::In => 25.4,
            Unit::Mm => 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    /// `None`: not typed yet (the model check reports it).
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
}

impl Node {
    pub fn new(id: impl Into<String>, x: f64, y: f64, z: f64) -> Self {
        Self { id: id.into(), x: Some(x), y: Some(y), z: Some(z) }
    }
    pub fn pos(&self) -> Option<[f64; 3]> {
        match (self.x, self.y, self.z) {
            (Some(x), Some(y), Some(z)) if x.is_finite() && y.is_finite() && z.is_finite() => Some([x, y, z]),
            _ => None,
        }
    }
}

/// How a four-node patch fills its inside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    /// Blended between opposite edges (ruled / bilinear for straight edges, Coons for curved ones).
    #[default]
    Ruled,
    /// Two triangles, diagonal from node 1 to node 3.
    Split13,
    /// Two triangles, diagonal from node 2 to node 4.
    Split24,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub id: String,
    pub nodes: Vec<String>,
    #[serde(default)]
    pub rule: Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    /// Circular arc through one point.
    Arc,
    /// Smooth curve through one or more points.
    Spline,
}

/// A curved patch edge between nodes `a` and `b`; edges without one are straight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub a: String,
    pub b: String,
    pub kind: EdgeKind,
    /// Points the edge passes through, in order from `a` to `b`.
    pub through: Vec<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub x: f64,
    pub y: f64,
    /// Needed only where two layers of surface share this X, Y.
    #[serde(default)]
    pub z: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub id: String,
    pub name: String,
    pub points: Vec<CurvePoint>,
}

/// What an offset is measured from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Source {
    /// A run through nodes: a patch edge where two consecutive nodes share one, else the shortest line along the surface.
    Path {
        nodes: Vec<String>,
    },
    /// A typed or imported curve.
    Curve {
        id: String,
    },
    Node {
        id: String,
    },
    /// Where the surface meets a plane of constant X, Y or Z (`axis` 0, 1, 2).
    Cut {
        axis: u8,
        value: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    pub source: Source,
    /// Distance along the surface.
    pub distance: f64,
    /// Which side of the source: +1 left, -1 right (seen from the surface normal, walking along the source).
    #[serde(default = "plus")]
    pub side: i8,
    /// Carry an open source straight on past its ends.
    #[serde(default = "yes")]
    pub extend: bool,
}

fn plus() -> i8 {
    1
}
fn yes() -> bool {
    true
}

/// Equally spaced points along one offset line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowSpec {
    pub offset: Offset,
    /// `Some`: this spacing along the line; `None`: `count` points spread evenly.
    #[serde(default)]
    pub pitch: Option<f64>,
    #[serde(default)]
    pub count: u32,
    /// Distance left free at the start and the end of the line.
    #[serde(default)]
    pub start_margin: f64,
    #[serde(default)]
    pub end_margin: f64,
    /// Start from the other end.
    #[serde(default)]
    pub reverse: bool,
    /// Which piece of the offset line, when it has several: the one passing nearest this point.
    #[serde(default)]
    pub near: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "lowercase")]
pub enum Method {
    /// Where two or three offset lines cross.
    Offsets {
        offsets: Vec<Offset>,
        /// The wanted crossing, when there are several: the one nearest this point.
        #[serde(default)]
        near: Option<[f64; 3]>,
    },
    /// The surface at a typed X, Y.
    Xy {
        x: f64,
        y: f64,
        /// Picks the layer where several share this X, Y.
        #[serde(default)]
        z_near: Option<f64>,
    },
    Row(RowSpec),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub show: bool,
    #[serde(flatten)]
    pub method: Method,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Allow points past the surface edge (the edge patches are continued).
    pub extrapolate: bool,
    /// How far past the edge, in project units.
    pub margin: f64,
    /// Wanted accuracy of distances and positions, in project units.
    pub tolerance: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { extrapolate: true, margin: 2.0, tolerance: 1e-4 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub schema: u32,
    pub name: String,
    pub revision: String,
    pub unit: Unit,
    pub nodes: Vec<Node>,
    pub patches: Vec<Patch>,
    pub edges: Vec<Edge>,
    pub curves: Vec<Curve>,
    pub points: Vec<Point>,
    pub settings: Settings,
}

impl Project {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    /// The curved shape of the edge between `a` and `b`, with `true` when it was typed from `b` to `a`.
    pub fn edge_shape(&self, a: &str, b: &str) -> Option<(&Edge, bool)> {
        self.edges.iter().find_map(|e| {
            if e.a == a && e.b == b {
                Some((e, false))
            } else if e.a == b && e.b == a {
                Some((e, true))
            } else {
                None
            }
        })
    }
    pub fn to_json(&self) -> String {
        let mut p = self.clone();
        p.schema = SCHEMA;
        serde_json::to_string_pretty(&p).unwrap_or_default()
    }
    pub fn from_json(text: &str) -> Result<Self, String> {
        let p: Project = serde_json::from_str(text).map_err(|e| format!("Not a taper surface project: {e}"))?;
        if p.schema == 0 || p.schema > SCHEMA {
            return Err(format!("This project has schema {}; this program reads up to {SCHEMA}.", p.schema));
        }
        Ok(p)
    }
}
