//! Load cases: which supports and loads act in a solve, and how strongly. A problem without cases solves every
//! support and load as entered. With cases, `Problem::active_case` picks one; its entries start as "included at
//! factor 1" (a support or load added later therefore joins every case), and a case records only its differences.
use crate::build::feature_points;
use crate::problem::{Load, Problem};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoadCase {
    pub name: String,
    /// Indices of `Problem::supports` that do not act in this case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports_off: Vec<usize>,
    /// `(index into Problem::loads, factor)` for every load whose factor is not 1 (0 switches it off).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_factors: Vec<(usize, f64)>,
}

/// A factored sum of load cases, `sum_k factor_k * case_k`: what a design combination (1.4 dead + 1.7 live) is. For a linear
/// static problem it is the superposition of the case results; for any other problem it is solved as a load case of its own
/// (`Problem::combined_case`), because contact, plasticity and prescribed temperatures do not superpose.
///
/// A factor may be a range `lo..hi` (pattern loading: a live load anywhere from 0 to 1.7): `terms` holds the lower end and
/// `upper` the upper end of every ranged term. The combination then stands for every loading with each ranged factor anywhere
/// in its range. For a linear static problem every result is linear in the factors, so the extremes of a signed field, and the
/// maximum of a convex one (von Mises), are reached at the end patterns: each ranged factor at its lower or upper end. Those
/// patterns are what is solved or added up ([`CaseCombination::patterns`]); nothing is sampled between the ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaseCombination {
    pub name: String,
    /// `(index into Problem::cases, factor)`; for a ranged term the lower end.
    pub terms: Vec<(usize, f64)>,
    /// `(index into Problem::cases, upper end)` of the ranged terms, ascending by case; empty for a plain combination.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upper: Vec<(usize, f64)>,
}

/// The most ranged factors one combination may have: 2^6 = 64 end patterns.
pub const MAX_RANGED: usize = 6;

impl CaseCombination {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_string(), terms: Vec::new(), upper: Vec::new() }
    }
    /// The factor of `case` in this combination (0 when it is not a term); the lower end of a ranged term.
    pub fn factor(&self, case: usize) -> f64 {
        self.terms.iter().filter(|(c, _)| *c == case).map(|(_, f)| f).sum()
    }
    /// The upper end of the factor of `case` (its factor when it is not ranged).
    pub fn upper_factor(&self, case: usize) -> f64 {
        self.upper.iter().find(|(c, _)| *c == case).map_or_else(|| self.factor(case), |(_, f)| *f)
    }
    /// Whether any factor is a range.
    pub fn is_ranged(&self) -> bool {
        !self.upper.is_empty()
    }
    /// Set the factor of `case` to one number; 0 removes the term.
    pub fn set_factor(&mut self, case: usize, factor: f64) {
        self.set_range(case, factor, factor);
    }
    /// Set the factor of `case` to `lo..hi` (`hi == lo` is one number); a plain 0 removes the term, a range keeps it.
    pub fn set_range(&mut self, case: usize, lo: f64, hi: f64) {
        self.terms.retain(|(c, _)| *c != case);
        self.upper.retain(|(c, _)| *c != case);
        if lo != 0.0 || hi != lo {
            self.terms.push((case, lo));
            self.terms.sort_by_key(|(c, _)| *c);
        }
        if hi != lo {
            self.upper.push((case, hi));
            self.upper.sort_by_key(|(c, _)| *c);
        }
    }
    /// The end patterns as `(mask, terms)`: bit `k` of `mask` puts the `k`-th ranged term (ascending case) at its upper end, the
    /// others at the lower end. A plain combination has one pattern, mask 0, its own terms. Refused with the reason for a range
    /// that is not finite or has its lower end not below its upper end, or more than [`MAX_RANGED`] ranged factors.
    pub fn patterns(&self) -> Result<Vec<(u32, Vec<(usize, f64)>)>, String> {
        if self.upper.len() > MAX_RANGED {
            return Err(format!("a combination may have at most {MAX_RANGED} ranged factors, this one has {}", self.upper.len()));
        }
        for &(c, hi) in &self.upper {
            let lo = self.factor(c);
            if !(lo.is_finite() && hi.is_finite() && lo < hi) {
                return Err(format!("the range of case {} must have a finite lower end below its upper end", c + 1));
            }
        }
        Ok((0..1u32 << self.upper.len())
            .map(|mask| {
                let terms = self.terms.iter().map(|&(c, lo)| (c, self.upper.iter().position(|(u, _)| *u == c).map_or(lo, |k| if mask >> k & 1 == 1 { self.upper[k].1 } else { lo }))).collect();
                (mask, terms)
            })
            .collect())
    }
}

/// One result a combination asks for: the combination itself, or one of its end patterns when it has ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct CombinationEntry {
    /// Index into `Problem::combinations`.
    pub combo: usize,
    /// The end pattern (see [`CaseCombination::patterns`]); 0 for a plain combination.
    pub mask: u32,
    /// Whether the combination has ranges (the entry is one end of them).
    pub ranged: bool,
    /// The combination's name; for an end pattern also its factors, `name [1.4 Dead + 1.7 Live]`.
    pub name: String,
    pub terms: Vec<(usize, f64)>,
    /// Why this combination has no pattern (its ranges are invalid): the entry then has no result.
    pub refusal: Option<String>,
}

impl Problem {
    /// The results the combinations ask for, in order: they follow the cases in a case set. A combination without ranges is one
    /// entry; one with `k` ranged factors is `2^k` end patterns.
    pub fn combination_entries(&self) -> Vec<CombinationEntry> {
        let mut out = Vec::new();
        for (j, c) in self.combinations.iter().enumerate() {
            match c.patterns() {
                Err(why) => out.push(CombinationEntry { combo: j, mask: 0, ranged: true, name: c.name.clone(), terms: c.terms.clone(), refusal: Some(why) }),
                Ok(patterns) if !c.is_ranged() => out.extend(patterns.into_iter().map(|(mask, terms)| CombinationEntry { combo: j, mask, ranged: false, name: c.name.clone(), terms, refusal: None })),
                Ok(patterns) => out.extend(patterns.into_iter().map(|(mask, terms)| {
                    let factors: Vec<String> = terms.iter().map(|(k, f)| format!("{f} {}", self.cases.get(*k).map_or("?", |c| c.name.as_str()))).collect();
                    CombinationEntry { combo: j, mask, ranged: true, name: format!("{} [{}]", c.name, factors.join(" + ")), terms, refusal: None }
                })),
            }
        }
        out
    }
}

impl LoadCase {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_string(), supports_off: Vec::new(), load_factors: Vec::new() }
    }
    pub fn support_on(&self, i: usize) -> bool {
        !self.supports_off.contains(&i)
    }
    pub fn factor(&self, load: usize) -> f64 {
        self.load_factors.iter().find(|(l, _)| *l == load).map_or(1.0, |(_, f)| *f)
    }
    pub fn set_support(&mut self, i: usize, on: bool) {
        self.supports_off.retain(|s| *s != i);
        if !on {
            self.supports_off.push(i);
            self.supports_off.sort_unstable();
        }
    }
    pub fn set_factor(&mut self, load: usize, factor: f64) {
        self.load_factors.retain(|(l, _)| *l != load);
        if factor != 1.0 {
            self.load_factors.push((load, factor));
            self.load_factors.sort_by_key(|(l, _)| *l);
        }
    }
    /// Forget entry `removed` of the supports (the later ones move up).
    fn support_removed(&mut self, removed: usize) {
        self.supports_off = self.supports_off.iter().filter(|s| **s != removed).map(|s| if *s > removed { s - 1 } else { *s }).collect();
    }
    fn load_removed(&mut self, removed: usize) {
        self.load_factors = self.load_factors.iter().filter(|(l, _)| *l != removed).map(|(l, f)| (if *l > removed { l - 1 } else { *l }, *f)).collect();
    }
}

impl Load {
    /// The load with every magnitude multiplied by `f` (a prescribed position or hole number is unchanged).
    pub fn scaled(&self, f: f64) -> Load {
        let mut l = self.clone();
        match &mut l {
            Load::Pressure { p, .. } => *p *= f,
            Load::Traction { tx, ty, tz, .. } => (*tx, *ty, *tz) = (*tx * f, *ty * f, *tz * f),
            Load::Force { fx, fy, fz, .. } => (*fx, *fy, *fz) = (*fx * f, *fy * f, *fz * f),
            Load::Bearing { fx, fy, .. } => (*fx, *fy) = (*fx * f, *fy * f),
            Load::Point { fx, fy, fz, .. } => (*fx, *fy, *fz) = (*fx * f, *fy * f, *fz * f),
            Load::Body { bx, by, bz } => (*bx, *by, *bz) = (*bx * f, *by * f, *bz * f),
        }
        l
    }
}

impl Problem {
    /// The active case, when there are cases.
    pub fn case(&self) -> Option<&LoadCase> {
        if self.cases.is_empty() {
            None
        } else {
            self.cases.get(self.active_case.min(self.cases.len() - 1))
        }
    }
    /// Index of the active case (0 when there are none).
    pub fn active_case_index(&self) -> usize {
        self.active_case.min(self.cases.len().saturating_sub(1))
    }
    /// The problem as one solve sees it: only the active case's supports and loads, at its factors. Without cases it
    /// is the problem itself. Everything a solve reads comes from this, so a case needs no other support in the solvers.
    pub fn resolved(&self) -> Problem {
        let Some(case) = self.case() else { return self.clone() };
        let mut p = self.clone();
        p.cases.clear();
        p.combinations.clear();
        p.active_case = 0;
        // A support or load a case switches off still refines the mesh, so every case meshes alike.
        p.case_features = feature_points(self);
        p.supports = self.supports.iter().enumerate().filter(|(i, _)| case.support_on(*i)).map(|(_, s)| s.clone()).collect();
        p.loads = self.loads.iter().enumerate().filter(|(i, _)| case.factor(*i) != 0.0).map(|(i, l)| if case.factor(i) == 1.0 { l.clone() } else { l.scaled(case.factor(i)) }).collect();
        p
    }
    /// Add a case (it becomes the active one) and return its index. The first case also keeps what the problem solved
    /// as before as "Case 1", so naming a second case never changes the first one's result.
    pub fn add_case(&mut self, name: &str) -> usize {
        if self.cases.is_empty() {
            self.cases.push(LoadCase::new("Case 1"));
        }
        self.cases.push(LoadCase::new(name));
        self.active_case = self.cases.len() - 1;
        self.active_case
    }
    pub fn remove_case(&mut self, i: usize) {
        if i < self.cases.len() {
            self.cases.remove(i);
            // A combination loses the removed case's term and renumbers the later ones; one left without a term is gone.
            for c in &mut self.combinations {
                let renumber = |t: &[(usize, f64)]| t.iter().filter(|(k, _)| *k != i).map(|(k, f)| (if *k > i { k - 1 } else { *k }, *f)).collect::<Vec<_>>();
                (c.terms, c.upper) = (renumber(&c.terms), renumber(&c.upper));
            }
            self.combinations.retain(|c| !c.terms.is_empty());
            // A single case left is the plain problem again.
            if self.cases.len() <= 1 {
                self.cases.clear();
                self.combinations.clear();
            }
            self.active_case = self.active_case.min(self.cases.len().saturating_sub(1));
        }
    }
    pub fn remove_support(&mut self, i: usize) {
        if i < self.supports.len() {
            self.supports.remove(i);
            self.cases.iter_mut().for_each(|c| c.support_removed(i));
        }
    }
    pub fn remove_load(&mut self, i: usize) {
        if i < self.loads.len() {
            self.loads.remove(i);
            self.cases.iter_mut().for_each(|c| c.load_removed(i));
        }
    }
}
