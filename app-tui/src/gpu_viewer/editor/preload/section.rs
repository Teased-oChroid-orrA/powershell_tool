//! The joint as a dimensioned section through the bolt axis, to scale: head, clamped members, nut and shank, with the
//! pressure cone the solver uses dashed. Plain data (`gpu_viewer::sketch`); the page draws it.
use crate::gpu_viewer::sketch::{Dim, Fill, Ink, Shape, Sketch};
use crate::toolboxes::preload_analysis::model::PreloadModel;

/// Head and nut heights and the thread stub past the nut, in shank diameters (the solver has no such length).
const HEAD: f64 = 0.55;
const STUB: f64 = 0.35;

/// The section, or `None` while the inputs make no joint (`model.output` is an error).
pub(super) fn sketch(model: &PreloadModel) -> Option<Sketch> {
    model.output.as_ref().ok()?;
    let total: f64 = model.members.iter().map(|m| m.thickness).sum();
    let shank = model.shank_diameter / 2.0;
    if !(total > 0.0 && shank > 0.0) {
        return None;
    }
    let nut = model.bearing_outer_radius;
    let head = if model.head_bearing_outer_radius > 0.0 { model.head_bearing_outer_radius } else { nut };
    let angle = model.solver_cone_angle_deg();
    let spread = total / 2.0 * angle.to_radians().tan();
    // A member with no outer diameter is drawn past the widest point of the cone.
    let unbounded = 1.2 * (head.max(nut) + spread);

    let mut out = Sketch { title: "SECTION".into(), caption: format!("dashed: the {angle:.1} deg pressure cone"), ..Sketch::default() };
    let mirrored = |x0: f64, x1: f64, y0: f64, y1: f64, fill: Fill| [1.0, -1.0].map(|side: f64| Shape::rect((side * x0).min(side * x1), y0, (side * x0).max(side * x1), y1).filled(fill).hatched());
    // y runs up from the nut face; member 0 is under the head.
    let mut top = total;
    let mut widest = 0.0f64;
    let mut spans = Vec::new();
    for (k, m) in model.members.iter().enumerate() {
        let bottom = top - m.thickness;
        let outer = if m.outer_diameter > 0.0 { m.outer_diameter / 2.0 } else { unbounded };
        let inner = m.hole_diameter / 2.0;
        widest = widest.max(outer);
        out.shapes.extend(mirrored(inner, outer, bottom, top, if k % 2 == 0 { Fill::Housing } else { Fill::Bushing }));
        spans.push((bottom, top, m.thickness));
        top = bottom;
    }
    let tall = HEAD * model.shank_diameter;
    out.shapes.push(Shape::rect(-head, total, head, total + tall).filled(Fill::Bushing));
    out.shapes.push(Shape::rect(-nut, -tall, nut, 0.0).filled(Fill::Bushing));
    let end = -tall - STUB * model.shank_diameter;
    out.shapes.push(Shape::line(vec![[-shank, total], [-shank, end], [shank, end], [shank, total]], Ink::Outline));
    out.shapes.push(Shape::line(vec![[0.0, total + tall * 1.3], [0.0, end - tall * 0.3]], Ink::Center));
    for side in [1.0, -1.0] {
        out.shapes.push(Shape::line(vec![[side * head, total], [side * (head.max(nut) + spread), total / 2.0], [side * nut, 0.0]], Ink::Ghost));
    }
    let right = widest;
    for &(y0, y1, t) in &spans {
        out.dims.push(Dim::Linear { a: [right, y0], b: [right, y1], horizontal: false, side: 1, tier: 0, text: crate::units::length(t, 3), ink: Ink::Thin });
    }
    if spans.len() > 1 {
        out.dims.push(Dim::Linear { a: [right, 0.0], b: [right, total], horizontal: false, side: 1, tier: 1, text: format!("grip {}", crate::units::length(total, 3)), ink: Ink::Thin });
    }
    out.dims.push(Dim::Linear { a: [-head, total + tall], b: [head, total + tall], horizontal: true, side: 1, tier: 0, text: format!("bearing {}", crate::units::length(2.0 * head, 3)), ink: Ink::Thin });
    out.dims.push(Dim::Linear { a: [-shank, end], b: [shank, end], horizontal: true, side: -1, tier: 0, text: format!("shank {}", crate::units::length(model.shank_diameter, 3)), ink: Ink::Thin });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_viewer::sketch::{clashes, layout, Rect};
    use crate::toolboxes::preload_analysis::joint_templates;

    #[test]
    fn every_template_draws_with_each_member_and_its_text_in_the_clear() {
        let measure = |t: &str| [6.2 * t.chars().count() as f32, 13.0];
        let area = Rect::new(0.0, 0.0, 620.0, 460.0);
        for preset in joint_templates::presets() {
            let mut model = PreloadModel::default();
            model.apply_template(&preset);
            let s = sketch(&model).expect(&preset.name);
            // Two halves per member, the head, the nut, the shank, the centre line and the two sides of the cone.
            assert_eq!(s.shapes.len(), 2 * model.members.len() + 6, "{}", preset.name);
            let l = layout(&s, area, &measure);
            assert_eq!(clashes(&l, area), Vec::<String>::new(), "{}", preset.name);
        }
    }

    #[test]
    fn no_joint_no_drawing() {
        let mut model = PreloadModel::default();
        model.commit_number(crate::toolboxes::preload_analysis::model::NumberTarget::BearingOuterRadius, 0.0);
        assert!(sketch(&model).is_none());
    }
}
