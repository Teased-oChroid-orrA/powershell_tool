//! US customary or SI on a workbench page. Stored values, solver inputs, case files and exported reports stay US
//! customary: only what a page shows ([`to_si`]) and what is typed into it ([`to_us`]) are converted.
//!
//! A page showing SI builds its snapshot while a [`Si`] guard lives. Under it the sites that write an input or a figure
//! without a unit beside it use [`length`] (millimetres), and input rows write [`places`] extra digits, so the SI figure
//! is converted from the value and not from its rounded inch text (12 mm would otherwise read back as 11.999 mm).

use std::cell::Cell;

thread_local! {
    static SHOWING_SI: Cell<bool> = const { Cell::new(false) };
}

/// While this lives, this thread is writing for a page that shows SI.
pub struct Si(bool);

impl Si {
    pub fn showing() -> Self {
        Self(SHOWING_SI.replace(true))
    }
}

impl Drop for Si {
    fn drop(&mut self) {
        SHOWING_SI.set(self.0);
    }
}

pub fn showing_si() -> bool {
    SHOWING_SI.get()
}

/// Decimals an input row writes: `dp`, or far more when the figure is about to be converted.
pub fn places(dp: usize) -> usize {
    if showing_si() {
        dp + 8
    } else {
        dp
    }
}

/// A length in inches written without a unit: `dp` decimals, or millimetres on a page showing SI.
pub fn length(inches: f64, dp: usize) -> String {
    if showing_si() {
        number(inches * INCH.factor, INCH.dp, false, false)
    } else {
        format!("{inches:.dp$}")
    }
}

/// What to write after a [`length`] that stands on its own ("" in US, where the page already reads inches).
pub fn length_suffix() -> &'static str {
    if showing_si() {
        " mm"
    } else {
        ""
    }
}

/// One US unit and its SI counterpart: `si = us * factor` (temperatures also shift).
#[derive(Debug, PartialEq)]
pub struct Unit {
    pub us: &'static str,
    pub si: &'static str,
    factor: f64,
    /// Decimals of an SI figure; small ones get more, so three figures stay.
    dp: usize,
    temperature: bool,
}

const fn unit(us: &'static str, si: &'static str, factor: f64, dp: usize) -> Unit {
    Unit { us, si, factor, dp, temperature: false }
}

const fn degrees(us: &'static str) -> Unit {
    Unit { us, si: "\u{b0}C", factor: 5.0 / 9.0, dp: 1, temperature: true }
}

const INCH: Unit = unit("in", "mm", 25.4, 3);
const TORQUE: f64 = 0.112_984_829_027_616_7;
const POUND_FORCE: f64 = 4.448_221_615_260_5;
const PSI: f64 = 0.006_894_757_293_168_361;

/// Longest spelling first: "in-lbf" is not inches.
static UNITS: &[Unit] = &[
    unit("lbf\u{b7}in", "N\u{b7}m", TORQUE, 3),
    unit("lbf-in", "N\u{b7}m", TORQUE, 3),
    unit("in\u{b7}lbf", "N\u{b7}m", TORQUE, 3),
    unit("in-lbf", "N\u{b7}m", TORQUE, 3),
    unit("in-lb", "N\u{b7}m", TORQUE, 3),
    unit("in/lbf", "mm/N", 25.4 / POUND_FORCE, 6),
    unit("lbf/in", "N/mm", POUND_FORCE / 25.4, 1),
    unit("psi\u{b7}in", "N/mm", POUND_FORCE / 25.4, 1),
    unit("in\u{b2}", "mm\u{b2}", 645.16, 1),
    unit("in^2", "mm^2", 645.16, 1),
    unit("lb/in^3", "kg/m^3", 27_679.904_710_203_122, 0),
    unit("in\u{b3}", "mm\u{b3}", 16_387.064, 0),
    unit("in^3", "mm^3", 16_387.064, 0),
    unit("in\u{2074}", "mm\u{2074}", 416_231.425_6, 0),
    unit("in^4", "mm^4", 416_231.425_6, 0),
    unit("lbf", "N", POUND_FORCE, 1),
    unit("psi", "MPa", PSI, 3),
    unit("ksi", "MPa", PSI * 1000.0, 1),
    unit("Msi", "GPa", PSI * 1000.0, 1),
    unit("microstrain/F", "microstrain/\u{b0}C", 1.8, 2),
    unit("uin/in/F", "um/m/\u{b0}C", 1.8, 2),
    degrees("\u{b0}F"),
    degrees("deg F"),
    degrees("F"),
    INCH,
];

impl Unit {
    /// `delta`: a temperature difference, which scales without the 32 degree shift.
    pub fn si_value(&self, us: f64, delta: bool) -> f64 {
        if self.temperature && !delta {
            (us - 32.0) * self.factor
        } else {
            us * self.factor
        }
    }

    pub fn us_value(&self, si: f64, delta: bool) -> f64 {
        if self.temperature && !delta {
            si / self.factor + 32.0
        } else {
            si / self.factor
        }
    }
}

/// The unit spelled `us` ("psi", "in").
pub fn named(us: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|u| u.us == us)
}

/// The unit a converted field ends with, for a row whose figure was written already in SI (a tolerance in "mm").
pub fn by_si_suffix(text: &str) -> Option<&'static Unit> {
    text.trim_end().ends_with(" mm").then(|| named("in")).flatten()
}

struct Number {
    start: usize,
    end: usize,
    value: f64,
    point: bool,
    grouped: bool,
    plus: bool,
}

fn digits(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    i
}

/// Every figure in `text` that stands on its own (not part of a name such as "7075-T6"). `groups`: "12,345" is one.
fn numbers(text: &str, groups: bool) -> Vec<Number> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let mut start = i;
        if start > 0 && matches!(b[start - 1], b'+' | b'-') && !(start > 1 && b[start - 2].is_ascii_alphanumeric()) {
            start -= 1;
        }
        let named = start > 0 && (b[start - 1].is_ascii_alphabetic() || matches!(b[start - 1], b'_' | b'.'));
        let mut end = digits(b, i);
        let mut grouped = false;
        while groups && b.get(end) == Some(&b',') && digits(b, end + 1) == end + 4 {
            end += 4;
            grouped = true;
        }
        let mut point = false;
        if b.get(end) == Some(&b'.') && b.get(end + 1).is_some_and(u8::is_ascii_digit) {
            end = digits(b, end + 1);
            point = true;
        }
        if matches!(b.get(end), Some(b'e' | b'E')) {
            let after = end + 1 + usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
            if b.get(after).is_some_and(u8::is_ascii_digit) {
                end = digits(b, after);
            }
        }
        if !named {
            if let Ok(value) = text[start..end].replace(',', "").parse::<f64>() {
                out.push(Number { start, end, value, point, grouped, plus: b[start] == b'+' });
            }
        }
        i = end;
    }
    out
}

/// The unit written right after a figure, and where it ends.
fn unit_after(text: &str, n: &Number) -> Option<(&'static Unit, usize, usize)> {
    let rest = &text[n.end..];
    let gap = rest.len() - rest.strip_prefix([' ', '\u{a0}', '\u{2009}']).unwrap_or(rest).len();
    let rest = &rest[gap..];
    let unit = UNITS.iter().find(|u| rest.starts_with(u.us) && !(u.us == "F" && gap == 0))?;
    let mut after = rest[unit.us.len()..].chars();
    let (next, then) = (after.next(), after.next());
    let continues = match next {
        Some(c) if c.is_alphanumeric() => true,
        Some('^' | '\u{b2}' | '\u{b3}' | '\u{2074}' | '/') => true,
        Some('-' | '\u{b7}') => then.is_some_and(char::is_alphabetic),
        // "3 in total", "1 in 5": the English word, after a whole number.
        Some(' ') => unit.us == "in" && !n.point && then.is_some_and(char::is_alphanumeric),
        _ => false,
    };
    (!continues).then_some((unit, n.end + gap, n.end + gap + unit.us.len()))
}

/// Whether two figures with `between` them share the unit written after the second ("0.499 to 0.501 in").
fn joined(between: &str, both_point: bool) -> bool {
    matches!(between, " / " | " to " | "\u{2013}" | " \u{2013} " | " .. " | ".." | " x " | " \u{d7} " | " \u{b1} ")
        || (both_point && matches!(between, "/" | "-" | " and " | " or " | " - "))
}

/// An SI figure: `dp` decimals, more for a small one so three figures stay.
fn number(v: f64, dp: usize, grouped: bool, plus: bool) -> String {
    let needed = if v == 0.0 || !v.is_finite() { 0 } else { (2 - v.abs().log10().floor() as i32).clamp(0, 9) as usize };
    let mut s = format!("{v:.*}", dp.max(needed));
    if grouped {
        let start = usize::from(s.starts_with('-'));
        let mut at = s.find('.').unwrap_or(s.len());
        while at > start + 3 {
            at -= 3;
            s.insert(at, ',');
        }
    }
    if plus && !s.starts_with('-') {
        s.insert(0, '+');
    }
    s
}

/// A temperature difference rather than a temperature, from the words around the figure.
pub fn is_difference(words: &str) -> bool {
    let w = words.to_lowercase();
    ["change", "\u{3b4}", "differential", "rise", "delta"].iter().any(|k| w.contains(k))
}

/// `text` with every "figure unit" pair in SI, and the unit of the last pair (what a field is typed in).
/// `delta`: the context says temperatures here are differences.
pub fn to_si_with(text: &str, delta: bool) -> (String, Option<&'static Unit>) {
    let found = numbers(text, true);
    // What each figure turns into: its unit, and the span of the unit text when it is written after this figure.
    let mut of: Vec<Option<(&'static Unit, Option<(usize, usize)>)>> = found.iter().map(|n| unit_after(text, n).map(|(u, a, b)| (u, Some((a, b))))).collect();
    let mut fraction = vec![false; found.len()];
    for k in (1..found.len()).rev() {
        let Some((unit, _)) = of[k] else { continue };
        if of[k - 1].is_some() || found[k - 1].end > found[k].start {
            continue;
        }
        let between = &text[found[k - 1].end..found[k].start];
        let both = found[k - 1].point && found[k].point;
        if between == "/" && !found[k - 1].point && !found[k].point {
            fraction[k] = true; // "1/4 in" is one figure
        } else if joined(between, both) {
            of[k - 1] = Some((unit, None));
        }
    }
    let mut out = String::with_capacity(text.len() + 8);
    let (mut done, mut last) = (0, None);
    for (k, n) in found.iter().enumerate() {
        let Some((unit, at)) = of[k] else { continue };
        let (start, value) = if fraction[k] { (found[k - 1].start, found[k - 1].value / n.value) } else { (n.start, n.value) };
        let difference = delta || is_difference(&text[..start]);
        out.push_str(&text[done..start]);
        out.push_str(&number(unit.si_value(value, difference), unit.dp, n.grouped, n.plus));
        done = n.end;
        if let Some((a, b)) = at {
            out.push_str(&text[n.end..a]);
            out.push_str(unit.si);
            done = b;
        }
        last = Some(unit);
    }
    out.push_str(&text[done..]);
    (out, last)
}

pub fn to_si(text: &str, delta: bool) -> String {
    to_si_with(text, delta).0
}

/// What was typed into an SI field, as the US text the program reads: every figure converted (a tolerance has two),
/// the SI unit dropped, full precision kept.
pub fn to_us(typed: &str, unit: &Unit, delta: bool) -> String {
    let typed = typed.replace(unit.si, "");
    let mut out = String::new();
    let mut done = 0;
    for n in numbers(&typed, false) {
        out.push_str(&typed[done..n.start]);
        let v = unit.us_value(n.value, delta);
        if n.plus && v >= 0.0 {
            out.push('+');
        }
        out.push_str(&v.to_string());
        done = n.end;
    }
    out.push_str(&typed[done..]);
    out.trim().to_string()
}

/// A column or axis title naming its unit ("Load (lbf)", "r [in]", "psi"): the title in SI and the unit of the bare
/// figures under it.
pub fn header(title: &str) -> Option<(String, &'static Unit)> {
    let t = title.trim_end();
    for u in UNITS.iter().filter(|u| u.us != "F") {
        if t == u.us {
            return Some((u.si.into(), u));
        }
        for (open, close) in [('(', ')'), ('[', ']')] {
            if let Some(head) = t.strip_suffix(close).and_then(|t| t.strip_suffix(u.us)).and_then(|t| t.strip_suffix(open)) {
                return Some((format!("{head}{open}{}{close}", u.si), u));
            }
        }
    }
    None
}

/// A bare figure (a table cell under a unit title) in SI, or unchanged if it is not one.
pub fn bare(text: &str, unit: &Unit) -> String {
    match numbers(text.trim(), true).as_slice() {
        [n] if n.start == 0 && n.end == text.trim().len() => number(unit.si_value(n.value, false), unit.dp, n.grouped, n.plus),
        _ => text.to_string(),
    }
}

/// A bare input figure (an edit box whose unit is in its label) in SI with extra precision for round-trip readback.
pub fn bare_input(text: &str, unit: &Unit) -> String {
    match numbers(text.trim(), true).as_slice() {
        [n] if n.start == 0 && n.end == text.trim().len() => number(unit.si_value(n.value, false), unit.dp + 4, n.grouped, n.plus),
        _ => text.to_string(),
    }
}

/// A list of units and nothing else ("in · lbf · psi · deg"), in SI.
pub fn unit_list(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split(" \u{b7} ").collect();
    let known = |p: &str| UNITS.iter().find(|u| u.us == p).map(|u| u.si).or((p == "deg").then_some("deg"));
    (parts.len() > 1).then(|| parts.iter().map(|p| known(p)).collect::<Option<Vec<_>>>())?.map(|v| v.join(" \u{b7} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(us: &str) -> &'static Unit {
        named(us).unwrap()
    }

    #[test]
    fn figures_with_units_read_in_si() {
        for (us, si) in [
            ("0.5000 in", "12.700 mm"),
            ("+0.0015 in", "+0.0381 mm"),
            ("4000.0 lbf", "17792.9 N"),
            ("12,345 psi", "85.116 MPa"),
            ("1,234,567 lbf", "5,491,627.6 N"),
            ("42.1 ksi", "290.3 MPa"),
            ("29.0 Msi", "199.9 GPa"),
            ("120.00 in-lbf", "13.558 N\u{b7}m"),
            ("360 lbf-in", "40.675 N\u{b7}m"),
            ("0.0750 in^2", "48.4 mm^2"),
            ("1.20e-6 in/lbf", "0.00000685 mm/N"),
            ("0.4990 to 0.5010 in", "12.675 to 12.725 mm"),
            ("0.250 x 1.000 in", "6.350 x 25.400 mm"),
            ("1/4 in", "6.350 mm"),
            ("range 0.10-0.20 in.", "range 2.540-5.080 mm."),
            ("(in service 0.00100 in)", "(in service 0.0254 mm)"),
            ("-40.0 psi", "-0.276 MPa"),
            ("0.0000 in", "0.000 mm"),
        ] {
            assert_eq!(to_si(us, false), si, "{us}");
        }
    }

    #[test]
    fn words_names_and_other_units_are_left_alone() {
        for s in ["7075-T6 plate", "2 in total", "1 in 5 joints", "3 members", "15.0 deg", "0.150", "\u{b1}10.0%", "1/4-28 UNF", "e/D 1.5", "M8x1.25", "in service", "0.5 rev", "2 F3"] {
            assert_eq!(to_si(s, false), s);
        }
    }

    #[test]
    fn a_temperature_shifts_and_a_difference_does_not() {
        assert_eq!(to_si("+212.0 \u{b0}F", false), "+100.0 \u{b0}C");
        assert_eq!(to_si("+180 F", true), "+100.0 \u{b0}C");
        assert_eq!(to_si("at service \u{394}T +180 \u{b0}F", false), "at service \u{394}T +100.0 \u{b0}C");
    }

    #[test]
    fn typed_si_comes_back_to_the_same_value() {
        for u in UNITS {
            for v in [0.0, 0.0001, 0.031, 0.5, 1.0, 12.7, 4000.0, 1.0e7, -0.0015] {
                for delta in [false, true] {
                    let typed = u.si_value(v, delta).to_string();
                    let back: f64 = to_us(&typed, u, delta).parse().unwrap();
                    assert!((back - v).abs() <= 1e-12 * v.abs().max(u.us_value(0.0, delta).abs()).max(1e-6), "{} {v} -> {typed} -> {back}", u.us);
                }
            }
        }
    }

    #[test]
    fn what_a_person_types_is_converted_figure_by_figure() {
        let inch = def("in");
        assert_eq!(to_us("12.7", inch, false), "0.5");
        assert_eq!(to_us("12.7 mm", inch, false), "0.5");
        assert_eq!(to_us("+25.4 -50.8", inch, false), "+1 -2");
        assert_eq!(to_us("\u{b1}25.4", inch, false), "\u{b1}1");
        assert_eq!(to_us("25.4 / 50.8", inch, false), "1 / 2");
        // Not a number stays not a number, so the field's own check refuses it.
        assert!(to_us("1,5", inch, false).parse::<f64>().is_err());
        assert!(to_us("1e", inch, false).parse::<f64>().is_err());
        assert!(to_us("abc", inch, false).parse::<f64>().is_err());
    }

    #[test]
    fn bare_lengths_and_extra_digits_only_while_showing_si() {
        assert_eq!((length(0.5, 4), places(4), length_suffix()), ("0.5000".into(), 4, ""));
        {
            let _si = Si::showing();
            assert_eq!((length(0.5, 4), places(4), length_suffix()), ("12.700".into(), 12, " mm"));
            // A metric entry reads back as typed: converted from the value, not from its rounded inch text.
            let shown = format!("{:.*} in", places(4), 12.0_f64 / 25.4);
            assert_eq!(to_si(&shown, false), "12.000 mm");
        }
        assert!(!showing_si());
    }

    #[test]
    fn titles_naming_a_unit_convert_their_column() {
        assert_eq!(header("Load (lbf)").map(|h| h.0), Some("Load (N)".into()));
        assert_eq!(header("r [in]").map(|h| h.0), Some("r [mm]".into()));
        assert_eq!(header("psi").map(|h| h.0), Some("MPa".into()));
        assert_eq!(header("angle (deg)"), None);
        assert_eq!(header("Margin"), None);
        assert_eq!(bare("1,000", def("psi")), "6.895");
        assert_eq!(bare("n/a", def("psi")), "n/a");
        assert_eq!(unit_list("in \u{b7} lbf \u{b7} psi \u{b7} deg"), Some("mm \u{b7} N \u{b7} MPa \u{b7} deg".into()));
        assert_eq!(unit_list("Press \u{b7} in"), None);
    }

    #[test]
    fn density_and_thermal_expansion_convert_and_round_trip() {
        assert_eq!(to_si("0.100 lb/in^3", false), "2768 kg/m^3");
        assert_eq!(to_si("12.5 microstrain/F", false), "22.50 microstrain/\u{b0}C");
        assert_eq!(to_si("12.5 uin/in/F", false), "22.50 um/m/\u{b0}C");
        assert_eq!(header("Density (lb/in^3)").map(|h| h.0), Some("Density (kg/m^3)".into()));
        assert_eq!(bare("0.100", def("lb/in^3")), "2768");

        let rho = def("lb/in^3");
        let rho_si = to_si("0.100 lb/in^3", false);
        let rho_us: f64 = to_us(&rho_si, rho, false).parse().unwrap();
        assert!((rho_us - 0.1).abs() < 1e-4);

        let alpha = def("microstrain/F");
        let alpha_si = to_si("12.5 microstrain/F", false);
        let alpha_us: f64 = to_us(&alpha_si, alpha, false).parse().unwrap();
        assert!((alpha_us - 12.5).abs() < 1e-12);
    }
}
