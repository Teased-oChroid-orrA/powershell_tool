//! What the page draws that is not text: the 3D picture (the session's `Scene`) and the two dimensioned drawings
//! (`gpu_viewer::sketch`, laid out here for the room the page says it has). Both are the native window's own data; the
//! page only paints them, so the label placement that is tested without a window (`sketch::clashes`) is the one shown.

use crate::gpu_viewer::sketch::{self, Fill, Ink, Layout, Rect, Sketch};
use crate::gpu_viewer::Scene;
use serde_json::{json, Value};

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 (the page decodes it with `atob`). Binary buffers go this way: a mesh as JSON numbers is three
/// times the size and slow to parse.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
    out
}

fn floats(v: impl Iterator<Item = f32>) -> String {
    base64(&v.flat_map(f32::to_le_bytes).collect::<Vec<u8>>())
}

/// The 3D picture: positions (x y z per vertex, scaled to a unit span), one colour value per vertex, triangles. The
/// colour range and its meaning go with it; `empty` marks the session's placeholder, whose label the page shows instead.
pub fn scene_message(s: &Scene) -> Value {
    let empty = crate::gpu_viewer::editor::drawing::is_empty(s);
    json!({
        "t": "scene", "label": s.label, "field": s.field_label, "range": s.range, "empty": empty,
        "n": s.positions.len(), "triangles": s.triangles.len() / 3,
        "pos": floats(s.positions.iter().flatten().copied()),
        "val": floats(s.samples.iter().map(|v| v[3])),
        // The other nodal fields of a solved model (the page offers them to colour by); the bridge adds each one's unit.
        "fields": s.fields.iter().map(|f| json!({"label": f.label, "range": f.range, "val": floats(f.values.iter().copied())})).collect::<Vec<_>>(),
        "tri": base64(&s.triangles.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>()),
    })
}

fn ink(i: Ink) -> &'static str {
    match i {
        Ink::Outline => "outline",
        Ink::Thin => "thin",
        Ink::Center => "center",
        Ink::Ghost => "ghost",
        Ink::Load => "load",
    }
}
fn fill(f: Fill) -> &'static str {
    match f {
        Fill::Housing => "housing",
        Fill::Bushing => "bushing",
        Fill::Hole => "hole",
    }
}
/// One decimal is a tenth of a pixel; more only makes the message longer.
fn r1(v: f32) -> f64 {
    (f64::from(v) * 10.0).round() / 10.0
}
fn pts(p: &[[f32; 2]]) -> Vec<[f64; 2]> {
    p.iter().map(|q| [r1(q[0]), r1(q[1])]).collect()
}

/// A laid-out drawing, in the pixels of the pane it was laid out for.
pub fn layout_json(l: &Layout, w: f32, h: f32) -> Value {
    json!({
        "w": w, "h": h, "scale": r1(l.scale),
        "regions": l.regions.iter().map(|r| json!({"p": pts(&r.points), "fill": fill(r.fill)})).collect::<Vec<_>>(),
        "strokes": l.strokes.iter().map(|s| json!({"p": pts(&s.points), "ink": ink(s.ink), "hatch": s.hatch})).collect::<Vec<_>>(),
        "heads": l.heads.iter().map(|h| json!({"tip": pts(&[h.tip])[0], "dir": [r1(h.dir[0]), r1(h.dir[1])], "ink": ink(h.ink)})).collect::<Vec<_>>(),
        "labels": l.labels.iter().map(|t| json!({"x": r1((t.rect.min[0] + t.rect.max[0]) / 2.0), "y": r1((t.rect.min[1] + t.rect.max[1]) / 2.0), "text": t.text, "ink": ink(t.ink)})).collect::<Vec<_>>(),
    })
}

/// How wide the page's text is, from what it measured of its own font: one average character, and a line's height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text {
    pub char_w: f32,
    pub line_h: f32,
}
impl Default for Text {
    /// About 11 px proportional type, until the page says what it has.
    fn default() -> Self {
        Self { char_w: 6.2, line_h: 13.0 }
    }
}

/// Lay each sketch out in its pane (`panes[i]` is the room of sketch `i`, `None` while that drawing is not on show).
/// A pane with no sketch to draw (the inputs describe no bushing in a housing) is `null`.
pub fn sketches_message(sketches: &[Sketch], panes: &[Option<(f32, f32)>], text: Text) -> Value {
    let measure = |t: &str| [text.char_w * t.chars().count() as f32, text.line_h];
    let drawn: Vec<Value> = panes
        .iter()
        .enumerate()
        .map(|(i, pane)| match (sketches.get(i), pane) {
            (Some(s), Some((w, h))) if *w > 40.0 && *h > 40.0 => {
                let mut v = layout_json(&sketch::layout(s, Rect::new(0.0, 0.0, *w, *h), &measure), *w, *h);
                v["title"] = json!(s.title);
                v["caption"] = json!(s.caption);
                v
            }
            _ => Value::Null,
        })
        .collect();
    json!({"t": "sketch", "panes": drawn, "any": !sketches.is_empty()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_with_every_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe, 0xfd, 0xfc]), "//79/A==");
    }

    #[test]
    fn a_scene_message_carries_one_value_and_three_coordinates_per_vertex() {
        let s = Scene { label: "case | hoop".into(), positions: vec![[0.0, 1.0, 2.0], [3.0, 4.0, 5.0], [6.0, 7.0, 8.0]], triangles: vec![0, 1, 2], samples: vec![[0.0, 0.0, 0.0, 9.0]; 3], times: vec![0.0], range: [-1.0, 1.0], gain: 1.0, harmonic_period: None, weld: Vec::new(), field_label: "Hoop stress".into(), fields: Vec::new() };
        let m = scene_message(&s);
        assert_eq!((m["n"].as_u64(), m["triangles"].as_u64()), (Some(3), Some(1)));
        assert_eq!(m["pos"].as_str().unwrap().len(), 48, "36 bytes");
        assert_eq!(m["val"].as_str().unwrap().len(), 16, "12 bytes");
        assert_eq!(m["empty"], false);
        assert_eq!(m["field"], "Hoop stress");
    }

    #[test]
    fn a_placeholder_scene_is_empty_however_it_is_labelled() {
        use crate::gpu_viewer::editor::drawing::empty;
        for label in ["vessel | nothing to draw", "Nothing to draw: no edge distance"] {
            assert_eq!(scene_message(&empty(label.into(), [0.0, 1.0]))["empty"], true, "{label}");
        }
    }
}
