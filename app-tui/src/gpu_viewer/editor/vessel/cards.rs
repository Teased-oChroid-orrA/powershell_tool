//! What the Pressure Vessel window shows: the chips and actions, the input and result cards of its panes, the line run's
//! view and the menus. Plain data built from the model; the page draws it. Row labels, values, margins and their tones are
//! the model's (`model::row_label`, `report::display_value`, `theme::{fmt_margin, tone_for_margin}`), every number comes
//! from `pressure-vessel-solver`.
use super::super::authoring::slug;
use super::{drawing, VesselAct, VesselSession};
use crate::gpu_viewer::{
    controller::UiAction,
    editor::{
        authoring::{Card, Relevance},
        session::{EditorAction, Tone},
    },
    menu::{Entry, Item, Menu},
    ui::{DockItem, Look, Mark, Plot, Series, Workbench, WorkbenchView},
};
use crate::theme::{fmt_margin, tone_for_margin, StatusTone};
use crate::toolboxes::pressure_vessel::{
    edit::Edit,
    model::{self, FieldRow},
    report::{self, display_value, head_error_text, passes},
};
use mechanics_core::lame::lame_constants;
use pressure_vessel_solver::{
    buckling::BucklingApplicability,
    failure::{governing, tresca_stress, von_mises_stress},
    geometry::{classify, GeometryClassification},
    stress::{stress_at_inner_surface_with_thermal, stress_at_outer_surface_with_thermal, stress_at_radius_with_thermal},
    thickness::ThicknessSolverOutcome,
};

fn act(a: VesselAct) -> UiAction {
    UiAction::Editor(EditorAction::Vessel(a))
}
fn entry(label: &str, shortcut: &str, a: VesselAct) -> Entry {
    Entry::new(label, shortcut, act(a))
}
fn line(text: impl Into<String>, tone: Tone) -> DockItem {
    DockItem::text(text, tone)
}
fn value(label: impl Into<String>, text: impl Into<String>) -> DockItem {
    DockItem::field(label, text, Tone::Normal, None, false)
}
fn psi(v: f64) -> String {
    format!("{v:.0} psi")
}
/// The window's tone for a margin's (`theme::tone_for_margin`): a pass reads on, a failure or a thin margin warns.
fn margin_tone(margin: f64) -> Tone {
    match tone_for_margin(margin) {
        StatusTone::Success => Tone::On,
        StatusTone::Warning | StatusTone::Danger => Tone::Warn,
        StatusTone::Neutral | StatusTone::Info => Tone::Normal,
    }
}
fn ok_tone(ok: bool) -> Tone {
    if ok {
        Tone::On
    } else {
        Tone::Warn
    }
}

impl VesselSession {
    /// Every check passes (`report::passes`).
    pub(super) fn all_pass(&self) -> bool {
        let rows = &self.model.rows;
        !rows.is_empty() && rows.iter().all(passes)
    }

    /// One line for the status bar: the verdict and what governs it, or why there is none.
    pub(super) fn verdict(&self) -> String {
        let m = &self.model;
        match (&m.geometry, &m.pressure) {
            (Err(e), _) => format!("Invalid geometry: {e}."),
            (_, Err(e)) => format!("Invalid pressure: {e}."),
            _ if m.rows.is_empty() => String::new(),
            _ => {
                let passed = m.rows.iter().filter(|r| passes(r)).count();
                let g = governing(&m.rows);
                format!("{}: {passed} / {} checks pass; {} governs, MS {}.", if self.all_pass() { "PASS" } else { "REVIEW" }, m.rows.len(), g.name, fmt_margin(g.margin))
            }
        }
    }

    // ------------------------------------------------------------------ the window

    pub(super) fn workbench_data(&self) -> Workbench {
        let m = &self.model;
        let never = |what: &str| Err(format!("nothing to {what}"));
        let valid = m.geometry.is_ok() && m.pressure.is_ok();
        let mut chips = vec![("in \u{b7} lbf \u{b7} psi".to_string(), Tone::Normal)];
        chips.push(match (valid, self.all_pass()) {
            (false, _) => ("INVALID".into(), Tone::Warn),
            (true, true) => ("PASS".into(), Tone::On),
            (true, false) => ("REVIEW".into(), Tone::Warn),
        });
        chips.push((if self.dirty { "unsaved" } else if self.path.exists() { "saved" } else { "not saved yet" }.into(), Tone::Dim));
        if self.walls.is_busy() && m.line.enabled {
            chips.push(("solving walls".into(), Tone::Dim));
        }
        let view = self.shown_view();
        let views = if m.line.enabled { vec![entry("3D vessel", "", VesselAct::ShowView(0)).checked(view == 0), entry("Line run", "", VesselAct::ShowView(1)).checked(view == 1)] } else { Vec::new() };
        let mut inputs = self.input_cards();
        inputs.extend(self.requirement_cards());
        inputs.extend(self.line_input_cards());
        let mut under = Vec::new();
        if m.line.enabled {
            under.push(Card::new("vessel-line-page", "Line run", Relevance::Primary, self.page_items()));
        }
        under.extend(self.curves_card());
        Workbench {
            chips,
            actions: vec![
                entry("Undo", "Ctrl/Cmd+Z", VesselAct::Undo).when(if self.undo.is_empty() { never("undo") } else { Ok(()) }),
                entry("Redo", "Ctrl/Cmd+Shift+Z", VesselAct::Redo).when(if self.redo.is_empty() { never("redo") } else { Ok(()) }),
                entry("Save", "Ctrl/Cmd+S", VesselAct::Save),
                entry("Export report", "", VesselAct::Export),
            ],
            inputs,
            inputs_note: "US customary inputs only (in, lbf, psi, ksi, deg F). The checks follow every edit.".into(),
            views,
            show: if view == 1 { WorkbenchView::Sketch(0) } else { WorkbenchView::Model },
            fields: Vec::new(),
            switches: Vec::new(),
            view_note: "View only \u{b7} the inputs drive the picture".into(),
            model_title: if valid { format!("{} \u{b7} remaining wall, coloured by stress", m.material().name) } else { "nothing to draw".into() },
            model_hint: "Drag to orbit \u{b7} wheel to zoom \u{b7} the drawn length is only for the picture".into(),
            hero: None,
            sketches: Vec::new(),
            results: self.result_cards(),
            dialog: None,
            look: Look::BoxedTwoRow,
            under,
            view_status: Some((self.verdict(), if self.all_pass() { Tone::On } else { Tone::Warn })),
        }
    }

    fn result_cards(&self) -> Vec<Card> {
        let mut cards = vec![self.verdict_card(), self.result_card()];
        cards.extend(self.check_cards());
        cards.extend(self.walls_card());
        cards.push(self.heads_card());
        cards.extend(self.line_result_cards());
        cards.push(self.drawing_card());
        cards.push(self.report_card());
        cards
    }

    /// The answer the page draws as its headline.
    fn verdict_card(&self) -> Card {
        let m = &self.model;
        let (headline, detail) = match (&m.geometry, &m.pressure) {
            (Err(e), _) => ("INVALID", format!("Invalid geometry: {e}.")),
            (_, Err(e)) => ("INVALID", format!("Invalid pressure: {e}.")),
            _ if m.rows.is_empty() => ("INVALID", "No check could be made.".into()),
            _ => {
                let passed = m.rows.iter().filter(|r| passes(r)).count();
                let g = governing(&m.rows);
                (if self.all_pass() { "PASS" } else { "REVIEW" }, format!("{passed} / {} checks pass; {} governs, MS {}.", m.rows.len(), g.name, fmt_margin(g.margin)))
            }
        };
        let item = DockItem::Verdict { headline: headline.into(), detail, tone: ok_tone(self.all_pass()), actions: Vec::new() };
        Card::new("vessel-verdict", "Verdict", Relevance::Primary, vec![item])
    }

    /// The report as it would be written, for the page's report step.
    fn report_card(&self) -> Card {
        let items = report::build_report_text(&self.model).lines().map(|l| line(l, Tone::Normal)).collect();
        Card::new("vessel-report", "Report", Relevance::Info, items)
    }

    /// Hoop, radial, axial and von Mises stress from the bore to the outside.
    fn curves_card(&self) -> Option<Card> {
        const STATIONS: usize = 40;
        let m = &self.model;
        let (Ok(g), Ok(p)) = (m.geometry, m.pressure) else { return None };
        let thermal = m.thermal_loading(m.material());
        let states: Vec<(f64, _)> = (0..=STATIONS)
            .map(|k| {
                let r = g.inner_radius + g.wall_thickness() * k as f64 / STATIONS as f64;
                (r, stress_at_radius_with_thermal(&g, &p, thermal.as_ref(), r.min(g.outer_radius)))
            })
            .collect();
        let series = |label: &str, color: u8, f: &dyn Fn(&pressure_vessel_solver::stress::StressState) -> f64| Series { label: label.into(), points: states.iter().map(|(r, s)| [*r, f(s) / 1000.0]).collect(), color, dashed: false };
        let list = vec![series("hoop", 0, &|s| s.hoop), series("radial", 2, &|s| s.radial), series("axial", 3, &|s| s.axial), series("von Mises", 1, &|s| von_mises_stress(s))];
        let peak = states.iter().map(|(r, s)| (*r, von_mises_stress(s) / 1000.0)).max_by(|a, b| a.1.total_cmp(&b.1));
        let marks = peak.map(|(r, v)| Mark { at: [r, v], text: format!("{v:.1} ksi"), color: 1 }).into_iter().collect();
        let plot = Plot { x_label: "radius (in)".into(), y_label: "ksi".into(), series: list, bands: Vec::new(), marks };
        Some(Card::new("vessel-curves", "Stress through the wall", Relevance::Context, vec![DockItem::Plot(plot)]))
    }

    /// One card per section of the input rows (`field_rows`), in the form's own order, each row's warning under it.
    fn input_cards(&self) -> Vec<Card> {
        let m = &self.model;
        let mut sections: Vec<(String, Vec<DockItem>)> = Vec::new();
        for row in model::field_rows() {
            if let FieldRow::Header(h) = row {
                sections.push((h.to_string(), Vec::new()));
                continue;
            }
            let editing = self.prompt.as_ref().filter(|p| matches!(row, FieldRow::Number(t) if p.edit == Edit::Number(t)));
            let text = editing.map_or_else(|| display_value(m, row), |p| p.text.clone());
            let tone = if editing.is_some() { Tone::Warn } else { Tone::Normal };
            let mut items = vec![DockItem::field(model::row_label(row), text, tone, Some(act(VesselAct::Row(row))), editing.is_some())];
            if let FieldRow::Number(t) = row {
                if let Some(hint) = t.validation_hint(m) {
                    items.push(line(format!("{}: {hint}", model::row_label(row)), Tone::Warn));
                }
            }
            match sections.last_mut() {
                Some(s) => s.1.extend(items),
                None => sections.push((String::new(), items)),
            }
        }
        sections
            .into_iter()
            .map(|(title, items)| {
                let title = if title.is_empty() { "Inputs".to_string() } else { title };
                Card::new(format!("vessel-{}", slug(&title)), title, Relevance::Primary, items)
            })
            .collect()
    }

    /// What governs and how the wall classifies.
    fn result_card(&self) -> Card {
        let m = &self.model;
        let items = match (&m.geometry, &m.pressure) {
            (Err(e), _) => vec![line(format!("Invalid geometry: {e}."), Tone::Warn), line("Use a positive nominal bore and remaining wall, nonnegative corrosion, and mill undertolerance below 100%.", Tone::Dim)],
            (_, Err(e)) => vec![line(format!("Invalid pressure: {e}."), Tone::Warn)],
            (Ok(g), Ok(_)) => {
                let gov = governing(&m.rows);
                vec![
                    value("Governing", gov.name),
                    DockItem::field("Margin of safety", fmt_margin(gov.margin), margin_tone(gov.margin), None, false),
                    value("Classification", if classify(g) == GeometryClassification::ThinWall { "Thin-wall" } else { "Thick-wall" }),
                    value("Inner diameter", format!("{:.4} in", 2.0 * g.inner_radius)),
                    value("Remaining wall", format!("{:.4} in", g.wall_thickness())),
                    value("Material", m.material().name),
                ]
            }
        };
        Card::new("vessel-result", "Result", Relevance::Primary, items)
    }

    /// Every check with its demand, capacity and margin; the minimum wall; the through-wall numbers.
    fn check_cards(&self) -> Vec<Card> {
        let m = &self.model;
        let (Ok(geometry), Ok(pressure)) = (m.geometry, m.pressure) else { return Vec::new() };
        let mut checks: Vec<DockItem> = m.rows.iter().map(|r| DockItem::field(r.name, format!("{} / {}  MS {}", psi(r.applied), psi(r.allowable), fmt_margin(r.margin)), margin_tone(r.margin), None, false)).collect();
        checks.push(line("Applied / allowable stress, margin of safety. Pass at MS of zero or more.", Tone::Dim));
        checks.push(match &m.buckling {
            BucklingApplicability::NotApplicable => line("Buckling: not applicable, no external pressure entered.", Tone::Dim),
            BucklingApplicability::InsufficientData => line("Buckling: insufficient data, enter an unsupported length.", Tone::Dim),
            BucklingApplicability::OutsideValidityRange => line("Buckling: outside the formulas' validity range (OD/t < 40).", Tone::Dim),
            BucklingApplicability::Evaluated(_) => line("Buckling: ring and Windenburg-Trilling short-span critical pressure, the larger governs.", Tone::Dim),
        });
        checks.push(if m.temperature_differential == 0.0 {
            line("Thermal: not applicable, no temperature differential entered.", Tone::Dim)
        } else {
            line(format!("Thermal: {:+.1} \u{b0}F (inner - outer) superposed into the stress checks.", m.temperature_differential), Tone::Normal)
        });
        let thickness = match &m.thickness_outcome {
            Some(ThicknessSolverOutcome::Converged(sol)) => {
                let mut v = vec![value(format!("Minimum remaining wall for MS {:.2}", m.required_ms), format!("{:.4} in", sol.wall_thickness))];
                v.extend(m.wall_allowance().map(|a| value("Minimum nominal wall", format!("{:.4} in", a.nominal_thickness(sol.wall_thickness)))));
                v.extend([
                value("Sizing outer diameter", format!("{:.4} in", 2.0 * sol.outer_radius)),
                line(format!("Entered nominal wall {:.4} in; remaining wall {:.4} in.", m.wall_thickness, geometry.wall_thickness()), ok_tone(geometry.wall_thickness() >= sol.wall_thickness)),
                line("Pressure only, without thermal stress or buckling. Sizing holds the analyzed bore fixed and grows OD.", Tone::Dim),
                ]);
                v
            }
            Some(ThicknessSolverOutcome::Infeasible { largest_radius_tried, best_margin_found }) => vec![
                line(format!("No outer radius up to {largest_radius_tried:.1} in reaches MS {:.2} (best {}).", m.required_ms, fmt_margin(*best_margin_found)), Tone::Warn),
            ],
            None => Vec::new(),
        };
        let thermal = m.thermal_loading(m.material());
        let (a, b) = (geometry.inner_radius, geometry.outer_radius);
        let (c1, c2) = lame_constants(a, b, pressure.internal_pressure, pressure.external_pressure);
        let mut wall = vec![
            line("sigma_theta = C1 + C2/r^2, sigma_r = C1 - C2/r^2", Tone::Dim),
            value("C1", psi(c1)),
            value("C2", format!("{c2:.1} psi\u{b7}in\u{b2}")),
        ];
        for (label, s) in [("Inner surface", stress_at_inner_surface_with_thermal(&geometry, &pressure, thermal.as_ref())), ("Outer surface", stress_at_outer_surface_with_thermal(&geometry, &pressure, thermal.as_ref()))] {
            wall.push(line(label, Tone::Title));
            wall.push(value("Radial / hoop / axial", format!("{:.0} / {:.0} / {:.0} psi", s.radial, s.hoop, s.axial)));
            wall.push(value("von Mises / Tresca", format!("{:.0} / {:.0} psi", von_mises_stress(&s), tresca_stress(&s))));
        }
        let mut cards = vec![Card::new("vessel-checks", "Failure checks", Relevance::Primary, checks)];
        if !thickness.is_empty() {
            cards.push(Card::new("vessel-thickness", "Minimum wall thickness", Relevance::Context, thickness));
        }
        cards.push(Card::new("vessel-wall", "Surface stresses", Relevance::Context, wall));
        cards
    }

    /// The ASME VIII-1 code check: required thickness at P, the vessel's remaining wall, the margin between them and
    /// MAWP. A rule's limit that is exceeded shows its reason instead of a number.
    fn heads_card(&self) -> Card {
        let h = &self.model.heads;
        let inputs = &self.model.head;
        let mut items = vec![value("Component", inputs.component.label())];
        items.push(match &h.required {
            Ok(t) => value(format!("Required thickness at {:.0} psi", inputs.pressure), format!("{t:.4} in")),
            Err(e) => line(head_error_text(e), Tone::Warn),
        });
        match h.provided {
            Some(t) => items.push(value("Provided (remaining wall)", format!("{t:.4} in"))),
            None => items.push(line("No provided thickness: the vessel inputs make no wall.", Tone::Warn)),
        }
        if let Some(m) = h.margin() {
            items.push(DockItem::field("Margin", format!("{} {}", fmt_margin(m), if m >= 0.0 { "adequate" } else { "short" }), margin_tone(m), None, false));
        }
        match &h.mawp {
            Some(Ok(p)) => items.push(DockItem::field("MAWP", psi(*p), ok_tone(*p >= inputs.pressure), None, false)),
            Some(Err(e)) => items.push(line(format!("MAWP: {}", head_error_text(e)), Tone::Warn)),
            None => {}
        }
        items.push(line("Thin-wall code rules (UG-27, UG-32). Dimensions in the corroded condition; S and E are entered, not looked up.", Tone::Dim));
        Card::new("vessel-heads", "Head / shell code check", Relevance::Context, items)
    }

    fn drawing_card(&self) -> Card {
        let items = match (&self.model.geometry, &self.model.pressure) {
            (Ok(g), Ok(_)) => vec![line(
                format!("Remaining wall, to scale, with a quarter cut away, coloured by stress. Nominal OD stays fixed; mill loss and internal corrosion enlarge the bore. The drawn length ({:.2} in, {} outer diameters) is only for the picture. Colour by chooses the stress.", drawing::LENGTH_PER_OD * 2.0 * g.outer_radius, drawing::LENGTH_PER_OD),
                Tone::Dim,
            )],
            _ => vec![line("Nothing to draw: the inputs make no vessel.", Tone::Warn)],
        };
        Card::new("vessel-drawing", "Drawing", Relevance::Info, items)
    }

    // ------------------------------------------------------------------ menus

    pub(super) fn menu_bar(&self) -> Vec<Menu> {
        let never = |what: &str| Err(format!("nothing to {what}"));
        let item = |label: &str, shortcut: &str, a: VesselAct| Item::Entry(entry(label, shortcut, a));
        let reload = entry("Reload from file", "", VesselAct::Reload).when(if self.path.exists() { Ok(()) } else { Err("the case has not been saved yet".into()) });
        vec![
            Menu { title: "File".into(), items: vec![item("Save", "Ctrl/Cmd+S", VesselAct::Save), item("Export report", "", VesselAct::Export), Item::Entry(reload)] },
            Menu {
                title: "Edit".into(),
                items: vec![
                    Item::Entry(entry("Undo", "Ctrl/Cmd+Z", VesselAct::Undo).when(if self.undo.is_empty() { never("undo") } else { Ok(()) })),
                    Item::Entry(entry("Redo", "Ctrl/Cmd+Shift+Z", VesselAct::Redo).when(if self.redo.is_empty() { never("redo") } else { Ok(()) })),
                ],
            },
            Menu {
                title: "Tools".into(),
                items: vec![
                    item("End condition", "", VesselAct::Row(FieldRow::ToggleEndCondition)),
                    item("Code component", "", VesselAct::Row(FieldRow::ToggleHeadComponent)),
                    item("Material", "", VesselAct::Row(FieldRow::OpenMaterialPicker)),
                    Item::Entry(entry("Line run", "", VesselAct::ToggleLineRun).checked(self.model.line.enabled)),
                ],
            },
        ]
    }
}
