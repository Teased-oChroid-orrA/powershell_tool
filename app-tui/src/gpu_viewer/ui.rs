//! Data the window chrome shows, supplied by the viewer and by authoring sessions: feature-tree nodes,
//! ribbon tabs and property rows. Plain data, no drawing: the egui front end (`gui`) renders and routes it.
use super::{controller::UiAction, editor::session::Tone, menu::Entry};

/// One row of the feature tree.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeNode {
    /// Stable within one tree; the expand/collapse state is keyed by it.
    pub id: u32,
    pub depth: u8,
    pub label: String,
    /// One character that says what kind of node this is (shown as a small coloured marker).
    pub glyph: char,
    /// The node owns the following deeper nodes and can be collapsed.
    pub collapsible: bool,
    pub selected: bool,
    pub tone: Tone,
    /// Click action (select the feature, show its properties).
    pub action: Option<UiAction>,
}
impl TreeNode {
    pub fn new(id: u32, depth: u8, glyph: char, label: impl Into<String>) -> Self {
        Self {
            id,
            depth,
            label: label.into(),
            glyph,
            collapsible: false,
            selected: false,
            tone: Tone::Normal,
            action: None,
        }
    }
    pub fn folder(mut self) -> Self {
        self.collapsible = true;
        self
    }
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
    pub fn on_click(mut self, action: UiAction) -> Self {
        self.action = Some(action);
        self
    }
}

/// Nodes hidden because an ancestor folder in `collapsed` is closed.
pub fn visible_nodes<'a>(
    nodes: &'a [TreeNode],
    collapsed: &std::collections::HashSet<u32>,
) -> Vec<&'a TreeNode> {
    let mut out = Vec::new();
    let mut hide_below: Option<u8> = None;
    for n in nodes {
        if let Some(d) = hide_below {
            if n.depth > d {
                continue;
            }
            hide_below = None;
        }
        out.push(n);
        if n.collapsible && collapsed.contains(&n.id) {
            hide_below = Some(n.depth);
        }
    }
    out
}

/// A titled group of ribbon buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct RibbonGroup {
    pub title: String,
    pub buttons: Vec<Entry>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RibbonTab {
    pub title: String,
    pub groups: Vec<RibbonGroup>,
}
impl RibbonTab {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            groups: Vec::new(),
        }
    }
    pub fn group(mut self, title: impl Into<String>, buttons: Vec<Entry>) -> Self {
        self.groups.push(RibbonGroup {
            title: title.into(),
            buttons,
        });
        self
    }
}

/// One line of a dock (property manager).
#[derive(Clone, Debug, PartialEq)]
pub enum DockItem {
    Heading(String),
    /// `hover`: `(on, off)` actions sent when the pointer enters / leaves the row (a preview of what a click would do).
    Line {
        text: String,
        tone: Tone,
        action: Option<UiAction>,
        focused: bool,
        hover: Option<(UiAction, UiAction)>,
    },
    /// A label with its value; a click (when `action` is set) edits it.
    Field {
        label: String,
        value: String,
        tone: Tone,
        action: Option<UiAction>,
        focused: bool,
    },
    Gap,
    /// Verified lower part of a live search bracket, from zero to `upper`.
    Bracket {
        lower: f64,
        upper: f64,
    },
    /// Contour colour bar with its value range.
    Legend { lo: f32, hi: f32 },
    /// A verdict banner: the headline (PASS / REVIEW) in its tone, a line under it and buttons.
    Verdict { headline: String, detail: String, tone: Tone, actions: Vec<Entry> },
    /// Large figures side by side (install and retained force).
    Figures(Vec<Figure>),
    /// A result: label and value, a short state or margin at the right in `note_tone`, and a dim line under it.
    Stat { label: String, value: String, note: String, note_tone: Tone, detail: String, action: Option<UiAction> },
    /// Horizontal bars on one scale from `lo` to `hi` with zero marked (margins of safety).
    Bars { rows: Vec<Bar>, lo: f64, hi: f64 },
    /// A small x-y plot.
    Plot(Plot),
    /// Chips side by side (case choices, a state and a button).
    Pills(Vec<super::page::Pill>),
    /// A supported line to scale with its margin curve.
    Run(Box<super::page::LineDrawing>),
    /// A table (the requirements).
    Table(Box<super::page::DockTable>),
    /// Toggle chips side by side (`checked` is each one's state); a click runs the entry's action.
    Chips { label: String, chips: Vec<crate::gpu_viewer::menu::Entry> },
    /// One choice of a few as a segmented control across the card (`checked` is the one chosen).
    Segmented(Vec<crate::gpu_viewer::menu::Entry>),
    /// Rows of a name and its figures under column heads (the failure modes by method).
    Compare(Box<Compare>),
}

/// A table of named rows with a detail line under each name and one figure per column: the first head titles the names.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Compare {
    pub heads: Vec<String>,
    pub rows: Vec<CompareRow>,
    /// A dim line under the rows.
    pub footer: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CompareRow {
    pub title: String,
    pub detail: String,
    /// One figure per column after the names.
    pub values: Vec<String>,
    /// The row that sets the answer: an accent bar at its left and a tint.
    pub governing: bool,
    /// A small bar under the detail, 0 to 1 (the governing row's share of the largest figure).
    pub bar: Option<f32>,
    /// A state chip after the figures.
    pub chip: Option<(String, Tone)>,
    /// An informational row: drawn dimmer.
    pub dim: bool,
}

/// One large figure: its label, value and unit, and dim lines under it.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub label: String,
    pub value: String,
    pub unit: String,
    pub detail: Vec<String>,
}

/// One bar: the value it is drawn to, its text, tone and a small tag (governing); a click runs `action`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub label: String,
    pub value: f64,
    pub text: String,
    pub tone: Tone,
    pub tag: String,
    pub action: Option<UiAction>,
}

/// Curves over x with shaded x bands (the parts), marked values, and axis titles.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Plot {
    pub x_label: String,
    pub y_label: String,
    pub series: Vec<Series>,
    pub bands: Vec<Band>,
    pub marks: Vec<Mark>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub label: String,
    pub points: Vec<[f64; 2]>,
    /// Which of the plot colours (0: accent, 1: warning, 2: good, 3: link, 4: bad).
    pub color: u8,
    pub dashed: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub x0: f64,
    pub x1: f64,
    pub label: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: [f64; 2],
    pub text: String,
    pub color: u8,
}

/// A workbench drawn as three fixed panes under the top bar (Bushing): the inputs, the views of the model and the
/// results. No tree, ribbon or step strip; the actions sit in the top bar. Plain data; `gui/workbench.rs` draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Workbench {
    /// Small chips after the title: the units, the verdict.
    pub chips: Vec<(String, Tone)>,
    /// The case's actions; the last is the main one (drawn in the accent colour).
    pub actions: Vec<Entry>,
    pub inputs: Vec<crate::gpu_viewer::editor::authoring::Card>,
    /// A dim line under the inputs.
    pub inputs_note: String,
    /// The view switch (`checked`: the one shown).
    pub views: Vec<Entry>,
    pub show: WorkbenchView,
    /// What the 3D view is coloured by (`checked`: current).
    pub fields: Vec<Entry>,
    /// Switches and buttons of the views (Quarter cut, Reset view).
    pub switches: Vec<Entry>,
    /// Right of the switches (view only: the inputs drive the picture).
    pub view_note: String,
    /// Title over the 3D view and a hint under it.
    pub model_title: String,
    pub model_hint: String,
    /// One governing result above the model. Workbenches without a primary numeric result leave this empty.
    pub hero: Option<WorkbenchHero>,
    pub sketches: Vec<crate::gpu_viewer::sketch::Sketch>,
    pub results: Vec<crate::gpu_viewer::editor::authoring::Card>,
    /// A confirmation shown over the window.
    pub dialog: Option<Dialog>,
    pub look: Look,
    /// Cards under the views in the centre pane (a plot), after the status line.
    pub under: Vec<crate::gpu_viewer::editor::authoring::Card>,
    /// A line between the views and `under`: what the last run did, in a tone.
    pub view_status: Option<(String, Tone)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkbenchHero {
    pub eyebrow: String,
    pub title: String,
    pub value: String,
    pub detail: String,
    pub footnote: String,
    pub tone: Tone,
}

/// How a workbench's panes draw their cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Look {
    /// Ruled sections on the pane (Bushing).
    #[default]
    Ruled,
    /// Rounded cards on the page, the views and the field as segmented switches (Plate Edge).
    Boxed,
    /// Rounded cards with a second toolbar row for a workbench with four views and three fields (Bushing).
    BoxedTwoRow,
}

/// Which views the centre pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkbenchView {
    /// The 3D view over the drawings.
    Split,
    /// The 3D view alone.
    Model,
    /// One drawing alone.
    Sketch(usize),
}

/// A confirmation: what will be done, the choices it has, a note, and Cancel / the action.
#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub title: String,
    pub intro: String,
    /// Label and text, one row each (what goes to the other window).
    pub rows: Vec<(String, String)>,
    pub options: Vec<DialogOption>,
    pub note: String,
    pub cancel: Entry,
    pub confirm: Entry,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DialogOption {
    pub label: String,
    pub detail: String,
    pub on: bool,
    pub enabled: bool,
    pub action: Option<UiAction>,
}
impl DockItem {
    pub fn text(text: impl Into<String>, tone: Tone) -> Self {
        DockItem::Line {
            text: text.into(),
            tone,
            action: None,
            focused: false,
            hover: None,
        }
    }
    pub fn row(
        text: impl Into<String>,
        tone: Tone,
        action: Option<UiAction>,
        focused: bool,
    ) -> Self {
        DockItem::Line {
            text: text.into(),
            tone,
            action,
            focused,
            hover: None,
        }
    }
    /// A clickable row that also previews its effect while the pointer is on it (`on`), and stops when it leaves (`off`).
    pub fn row_with_preview(
        text: impl Into<String>,
        tone: Tone,
        action: UiAction,
        on: UiAction,
        off: UiAction,
    ) -> Self {
        DockItem::Line {
            text: text.into(),
            tone,
            action: Some(action),
            focused: false,
            hover: Some((on, off)),
        }
    }
    /// The row as plain text (labels and values joined), for tests and logs.
    pub fn plain_text(&self) -> Option<String> {
        match self {
            DockItem::Line { text, .. } => Some(text.clone()),
            DockItem::Field { label, value, .. } => Some(format!("{label}  {value}")),
            DockItem::Stat { label, value, note, detail, .. } => Some(format!("{label}  {value}  {note}  {detail}").trim_end().to_string()),
            DockItem::Verdict { headline, detail, .. } => Some(format!("{headline}  {detail}")),
            DockItem::Figures(f) => Some(f.iter().map(|f| format!("{}  {} {}  {}", f.label, f.value, f.unit, f.detail.join("  "))).collect::<Vec<_>>().join("  |  ")),
            DockItem::Bars { rows, .. } => Some(rows.iter().map(|b| format!("{}  {}  {}", b.label, b.text, b.tag).trim_end().to_string()).collect::<Vec<_>>().join("  |  ")),
            DockItem::Pills(p) => Some(p.iter().map(|p| p.text.clone()).collect::<Vec<_>>().join("  |  ")),
            DockItem::Table(t) => Some(t.rows.iter().map(|r| r.cells.iter().filter_map(|c| match c {
                super::page::Cell::Text { text, .. } | super::page::Cell::Wall { text, .. } | super::page::Cell::Chip { text, .. } => Some(text.clone()),
                super::page::Cell::Button { .. } => None,
            }).collect::<Vec<_>>().join("  ")).collect::<Vec<_>>().join("\n")),
            DockItem::Segmented(e) => Some(e.iter().map(|c| format!("[{}] {}", if c.checked == Some(true) { "x" } else { " " }, c.label)).collect::<Vec<_>>().join(" ")),
            DockItem::Compare(c) => Some(c.rows.iter().map(|r| format!("{}  {}", r.title, r.values.join("  "))).collect::<Vec<_>>().join("\n")),
            DockItem::Chips { label, chips } => Some(format!("{label} {}", chips.iter().map(|c| format!("[{}] {}", if c.checked == Some(true) { "x" } else { " " }, c.label)).collect::<Vec<_>>().join(" "))),
            _ => None,
        }
    }
    pub fn field(
        label: impl Into<String>,
        value: impl Into<String>,
        tone: Tone,
        action: Option<UiAction>,
        focused: bool,
    ) -> Self {
        DockItem::Field {
            label: label.into(),
            value: value.into(),
            tone,
            action,
            focused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn tree() -> Vec<TreeNode> {
        vec![
            TreeNode::new(1, 0, '+', "Geometry").folder(),
            TreeNode::new(2, 1, 'o', "Outer"),
            TreeNode::new(3, 1, 'o', "Hole 1"),
            TreeNode::new(4, 0, '+', "Loads").folder(),
            TreeNode::new(5, 1, '>', "Traction"),
            TreeNode::new(6, 0, '*', "Results"),
        ]
    }
    fn ids(v: &[&TreeNode]) -> Vec<u32> {
        v.iter().map(|n| n.id).collect()
    }

    #[test]
    fn collapsing_a_folder_hides_exactly_its_descendants() {
        let t = tree();
        assert_eq!(ids(&visible_nodes(&t, &HashSet::new())), [1, 2, 3, 4, 5, 6]);
        assert_eq!(ids(&visible_nodes(&t, &HashSet::from([1]))), [1, 4, 5, 6]);
        assert_eq!(
            ids(&visible_nodes(&t, &HashSet::from([4]))),
            [1, 2, 3, 4, 6]
        );
        assert_eq!(ids(&visible_nodes(&t, &HashSet::from([1, 4]))), [1, 4, 6]);
        // Collapsing a leaf (not a folder) does nothing.
        assert_eq!(
            ids(&visible_nodes(&t, &HashSet::from([6, 2]))),
            [1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn nested_folders_collapse_with_their_parent() {
        let t = vec![
            TreeNode::new(1, 0, '+', "A").folder(),
            TreeNode::new(2, 1, '+', "B").folder(),
            TreeNode::new(3, 2, 'o', "C"),
            TreeNode::new(4, 1, 'o', "D"),
            TreeNode::new(5, 0, 'o', "E"),
        ];
        assert_eq!(ids(&visible_nodes(&t, &HashSet::from([2]))), [1, 2, 4, 5]);
        assert_eq!(ids(&visible_nodes(&t, &HashSet::from([1]))), [1, 5]);
    }
}

/// One row of a value card.
#[derive(Clone, Debug, PartialEq)]
pub enum CardRow {
    /// A dropdown that dispatches the selected typed command.
    Select {
        label: String,
        selected: String,
        options: Vec<(String, super::controller::UiAction)>,
    },
    /// A switch (a held direction, a support kept in a case).
    Toggle {
        label: String,
        on: bool,
        action: super::controller::UiAction,
    },
    /// A text field; edits are reported with `index` (`Authoring::card_field`).
    Field {
        label: String,
        text: String,
        index: usize,
        unit: String,
    },
    /// A line of explanation.
    Text(String),
    /// A pickable line (a material of the library): `label`, a dim `detail`, and what choosing it does.
    Choice {
        label: String,
        detail: String,
        action: super::controller::UiAction,
        current: bool,
    },
}

/// A small form the window shows next to the face it concerns: a constraint's directions, a load's numbers, a
/// load case's switches. `apply` runs on the button or Enter, `cancel` on the button or Esc.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueCard {
    pub title: String,
    /// Width in points.
    pub width: f32,
    /// Small caption beside the title (the Nastran card the form writes).
    pub tag: String,
    pub rows: Vec<CardRow>,
    pub apply_label: String,
    pub apply: super::controller::UiAction,
    pub cancel: super::controller::UiAction,
}

/// What a bench without a 3D model (Search) shows where the model would be: a bar of text inputs and buttons,
/// quick switches, a notice, live progress, a few figures, a table and the detail of its selected row. Plain data
/// like the rest of the chrome; `gui/document.rs` draws it and reports edits as `Outcome::DocField`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Document {
    pub precision: Option<super::editor::stackup::PrecisionPage>,
    pub policy: Option<DocTable>,
    /// Optional native page shell for a document-style workbench.
    pub sidebar: Option<DocSidebar>,
    /// Optional page heading and orientation text.
    pub header: Option<DocHeader>,
    pub inputs: Vec<DocInput>,
    /// A second row of inputs under the first, the bar's full width (Exclude, while its switch is on).
    pub extra_inputs: Vec<DocInput>,
    /// Beside the inputs; the first is the main action (drawn in the accent colour).
    pub buttons: Vec<Entry>,
    /// Switches under the bar (`Entry::checked`).
    pub chips: Vec<Entry>,
    /// How the Find text is read (Auto / Words / Sentence), one segmented choice beside the Find box (Search only).
    pub reading: Vec<Entry>,
    /// How the Find terms combine (any line / all in file / proximity), one segmented choice under the bar (Search only).
    pub matching: Vec<Entry>,
    pub notice: Option<DocNotice>,
    pub progress: Option<DocProgress>,
    /// Figures shown as small tiles: label and value.
    pub stats: Vec<(String, String)>,
    pub table: DocTable,
    pub detail: Option<DocDetail>,
    /// Buttons in the bar that open a popover of option cards (Options, Index, Report): the page has no docks, so the
    /// settings take room only while they are open.
    pub panels: Vec<DocPanel>,
    /// A card the page must answer before going on (the file types to search), centred over a dimmed page.
    pub modal: Option<DocModal>,
    /// A thin status strip along the page's bottom edge (Search: index state, counts, a warning).
    pub ribbon: Option<DocRibbon>,
    /// A card between the bar and the results for what Find found besides files (passages, conditions).
    pub insight: Option<DocInsight>,
    /// A left rail of choices that narrow the table (Material Lookup's groups, basis, form and property limits).
    /// Search keeps its own in `sidebar`.
    pub rail: Option<DocNarrow>,
    /// A tray along the page's bottom edge holding what was set aside for comparison.
    pub basket: Option<DocBasket>,
}

/// The compare basket: fixed slots (filled first), then the two buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct DocBasket {
    pub slots: Vec<Option<DocBasketSlot>>,
    /// Shown in an empty slot.
    pub empty: String,
    pub compare: Entry,
    pub clear: Entry,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocBasketSlot {
    pub name: String,
    pub detail: String,
    pub remove: UiAction,
}

/// A row's own box in the first cell: ticked while the row is in the basket; a click on it runs `action` and
/// leaves the row's own click (the highlight) alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DocMark {
    pub on: bool,
    pub action: UiAction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocInsight {
    pub title: String,
    /// Pills under the title (a sentence's conditions).
    pub chips: Vec<Entry>,
    pub items: Vec<DockItem>,
}

/// The page's bottom status strip: a state dot with its label, quiet facts, an optional progress track and a warning.
#[derive(Clone, Debug, PartialEq)]
pub struct DocRibbon {
    pub state: String,
    pub tone: Tone,
    pub facts: Vec<String>,
    /// A segmented progress track (0..=1) labelled `progress_label`, shown while something is being built.
    pub progress: Option<(String, f32)>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocSidebar {
    pub recent_searches: Vec<DocSidebarRecent>,
    pub clear_recents: Option<UiAction>,
    pub index_state: String,
    pub index_name: String,
    pub index_detail: String,
    /// Choices that narrow the results already found; `None` while there are none.
    pub narrow: Option<DocNarrow>,
    /// No search has been started yet: the page shows its opening screen (headline, the search card, recent searches,
    /// presets and the index card) instead of results.
    pub idle: bool,
    /// Saved settings, applied or deleted from the opening screen and the Presets menu.
    pub presets: Vec<DocPreset>,
    /// Saves the current settings as a preset.
    pub save_preset: UiAction,
    /// The fast index's actions in order: build / update, stop, verify content (disabled ones carry a reason).
    pub index_actions: Vec<Entry>,
    /// Also search every other folder that has a fast index (`inputs` folder row).
    pub also_indexed: Entry,
    /// Files in the fast index, for the header's index pill.
    pub index_files: Option<usize>,
    /// The index is being built (the pill pulses and the Stop action shows).
    pub index_building: bool,
}

/// A saved set of Search settings.
#[derive(Clone, Debug, PartialEq)]
pub struct DocPreset {
    pub label: String,
    pub apply: UiAction,
    pub delete: UiAction,
}

/// The sidebar's "narrow results" block: sections of options, a count of what is shown and a way back.
#[derive(Clone, Debug, PartialEq)]
pub struct DocNarrow {
    /// The block's heading ("NARROW RESULTS") and what is counted ("files").
    pub title: String,
    pub noun: String,
    pub sections: Vec<DocNarrowSection>,
    /// Sliders under the sections (property limits); a drag reports the value as a `DocField` of the slider's id.
    pub sliders: Vec<DocSlider>,
    pub shown: usize,
    pub total: usize,
    /// Drops every choice; `None` when none is active.
    pub clear: Option<UiAction>,
}

/// A limit on a number: the slider runs `min..=max`; an end that means "no limit" reports an empty text.
#[derive(Clone, Debug, PartialEq)]
pub struct DocSlider {
    pub id: u8,
    pub label: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: usize,
    pub unit: String,
    /// The end of the range that leaves the number unlimited.
    pub free_at_max: bool,
    /// A limit is set (the value is drawn in the accent colour).
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocNarrowSection {
    pub title: String,
    /// Short options laid out as pills (the date window) rather than checkboxes with counts.
    pub pills: bool,
    pub options: Vec<DocNarrowOption>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocNarrowOption {
    pub label: String,
    /// Results this option would show with the other choices kept.
    pub count: usize,
    pub on: bool,
    pub action: UiAction,
}

/// An active choice shown over the table; a click takes it back.
#[derive(Clone, Debug, PartialEq)]
pub struct DocChip {
    pub label: String,
    pub remove: UiAction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocSidebarRecent {
    pub label: String,
    pub action: UiAction,
    pub remove: UiAction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocHeader {
    pub eyebrow: String,
    pub title: String,
    pub subtitle: String,
}

/// A bar button and the cards its popover shows.
#[derive(Clone, Debug, PartialEq)]
pub struct DocPanel {
    pub label: String,
    /// A short state shown on the button (the index is on).
    pub badge: Option<String>,
    /// Work in progress, 0..=1: the button's border (or, once opened, the popover's border) fills clockwise.
    pub progress: Option<f32>,
    /// Text inputs drawn above the cards (the output folder, with its Browse button).
    pub inputs: Vec<DocInput>,
    /// Pills drawn under the inputs and above the cards (Search's parsed conditions).
    pub chips: Vec<Entry>,
    pub cards: Vec<crate::gpu_viewer::editor::authoring::Card>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocModal {
    pub card: crate::gpu_viewer::editor::authoring::Card,
    /// What closing it (Esc, a click outside, Done) does.
    pub close: UiAction,
}

/// How to write what goes into an input, opened from a link beside its label. A row with an `example` puts that
/// text into the input when clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct DocHelp {
    pub link: String,
    pub title: String,
    pub intro: String,
    pub sections: Vec<HelpSection>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HelpSection {
    pub title: String,
    pub rows: Vec<HelpRow>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HelpRow {
    pub code: String,
    pub text: String,
    pub example: Option<String>,
}

/// A text input of a document. Each edit is reported with `id`; Enter runs `submit`.
#[derive(Clone, Debug, PartialEq)]
pub struct DocInput {
    pub id: u8,
    pub label: String,
    pub text: String,
    pub hint: String,
    /// Shown under the input in the warning colour (an invalid regex).
    pub error: Option<String>,
    /// A line under the input that explains what it will do (the parsed filter groups).
    pub note: Option<String>,
    pub submit: Option<UiAction>,
    /// Also submit when the field loses focus, for calculations with committed edits.
    pub commit_on_blur: bool,
    /// Share of the bar's width (inputs split the room left by the buttons in these proportions).
    pub grow: f32,
    /// A button drawn inside the input's right end (Browse).
    pub trailing: Option<Entry>,
    /// A guide to what can be typed, behind a link beside the label.
    pub help: Option<DocHelp>,
    /// A segmented choice right of the input (how an exclusion applies); the checked entry is the current one.
    pub choices: Vec<Entry>,
    /// `choices` are suggestions for what to type: drawn as pills in an overlay under the input while it has focus
    /// (no page space of their own), not as a segmented control.
    pub suggest: bool,
}

/// A banner over the table with its actions (the fast index is out of date: Update / Not now).
#[derive(Clone, Debug, PartialEq)]
pub struct DocNotice {
    pub text: String,
    pub tone: Tone,
    pub actions: Vec<Entry>,
}

/// A computation in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct DocProgress {
    /// `None`: not measurable yet (scanning folders); the bar then moves without a value.
    pub fraction: Option<f32>,
    pub headline: String,
    /// Rate, time left and elapsed.
    pub detail: String,
    /// What is being worked on right now: name and its own status.
    pub active: Vec<(String, String)>,
    /// Compact metrics kept inside the progress dock.
    pub metrics: Vec<(String, String)>,
    pub cancel: Option<Entry>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocTable {
    pub title: String,
    /// Choices that narrow the rows, drawn after the title with a click to take one back.
    pub chips: Vec<DocChip>,
    /// A filter over the rows, drawn in the table's header.
    pub filter: Option<DocInput>,
    pub columns: Vec<DocColumn>,
    pub rows: std::sync::Arc<Vec<DocRow>>,
    /// Shown instead of the rows when there are none.
    pub empty_title: String,
    pub empty_body: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocColumn {
    pub title: String,
    /// Width in points; 0 takes what the other columns leave.
    pub width: f32,
    /// Right-aligned (numbers).
    pub right: bool,
    /// A click on the header sorts by this column.
    pub sort: Option<UiAction>,
    /// The table is sorted by this column: `Some(true)` ascending.
    pub sorted: Option<bool>,
}

/// One row: its cells (the first may have a dim second line, `sub`), what a click and a double click do.
#[derive(Clone, Debug, PartialEq)]
pub struct DocRow {
    pub cells: Vec<String>,
    pub sub: String,
    pub selected: bool,
    pub select: UiAction,
    pub open: Option<UiAction>,
    /// A small badge after the first cell (the file type).
    pub badge: Option<String>,
    /// A box before the name that sets the row aside for comparison.
    pub mark: Option<DocMark>,
    /// A small pill on the second line (Search: this file has identical copies or other versions).
    pub cue: Option<DocCue>,
    /// The first matching lines of a Search result, drawn under the name on its card.
    pub snippets: Vec<DocSnippet>,
}

/// One matching line of a result card: its line number, the text and the byte ranges to highlight.
#[derive(Clone, Debug, PartialEq)]
pub struct DocSnippet {
    pub line: i32,
    pub text: String,
    pub marks: Vec<(usize, usize)>,
}

/// A short fact about a row, with the longer explanation shown on hover.
#[derive(Clone, Debug, PartialEq)]
pub struct DocCue {
    pub text: String,
    pub hint: String,
}

/// The selected row in full: a title, a subtitle, actions and the text blocks that matter (the matching lines).
#[derive(Clone, Debug, PartialEq)]
pub struct DocDetail {
    pub drawing: Option<DocDrawing>,
    /// A property grid shown instead of the blocks (a material's values, a side-by-side comparison).
    pub grid: Option<DocGrid>,
    pub title: String,
    pub subtitle: String,
    /// Measured scores behind this result, drawn as labelled meters under the subtitle.
    pub signals: Vec<DocSignal>,
    /// Short facts about the result (a PDF to double-check, entity suggestions), drawn as pills.
    pub notes: Vec<DocNote>,
    pub actions: Vec<Entry>,
    /// Actions and findings about this file (Search: possible related documents and the exact-line comparison), drawn
    /// under the actions row; empty draws nothing.
    pub related: Vec<DockItem>,
    /// Previous/next match controls shown in the detail heading.
    pub match_navigation: Option<DocMatchNavigation>,
    /// One-based source line to bring into view in the detail's own scroll area.
    pub scroll_to_line: Option<i32>,
    /// Changes on each requested match navigation, so the view consumes each scroll request once.
    pub scroll_request: Option<u64>,
    pub blocks: Vec<DocBlock>,
    /// Full extracted document, when the page offers selectable text.
    pub text: Option<DocText>,
    /// Shown when there are no blocks.
    pub empty: String,
}

/// A short fact drawn as a pill; `hint` (when set) is the longer explanation shown on hover.
#[derive(Clone, Debug, PartialEq)]
pub struct DocNote {
    pub text: String,
    pub hint: String,
}
impl DocNote {
    pub fn new(text: impl Into<String>, hint: impl Into<String>) -> Self {
        Self { text: text.into(), hint: hint.into() }
    }
}

/// One score in `0..=1` with a plain-language explanation shown when the pointer rests on its meter.
#[derive(Clone, Debug, PartialEq)]
pub struct DocSignal {
    pub label: String,
    pub fraction: f32,
    pub hint: String,
    /// The headline score: drawn first and in the accent colour.
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocMatchNavigation {
    pub current: usize,
    pub total: usize,
    pub previous: UiAction,
    pub next: UiAction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocText {
    pub content: std::sync::Arc<str>,
    /// Non-overlapping UTF-8 byte ranges in `content`.
    pub marks: std::sync::Arc<[(usize, usize)]>,
}

/// Labelled values in columns: a header, then rows whose first cell is the label. Cells listed in `best` are drawn in
/// the good colour (the best value of a comparison row); a `section` row is a heading across the grid.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocGrid {
    pub columns: Vec<String>,
    pub rows: Vec<DocGridRow>,
    /// A dim line under the grid (what the marks mean, where the values come from).
    pub note: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocGridRow {
    pub cells: Vec<String>,
    pub best: Vec<usize>,
    pub section: bool,
}

/// A numbered line with optional context lines around it; `marks` are byte ranges of `text` to highlight.
#[derive(Clone, Debug, PartialEq)]
pub struct DocBlock {
    pub number: i32,
    pub before: Option<String>,
    pub text: String,
    pub after: Option<String>,
    pub marks: Vec<(usize, usize)>,
    /// Small tags beside the number (the filters that matched).
    pub tags: Vec<String>,
}

/// Engineering-coordinate section, transformed once by the native painter.
#[derive(Clone, Debug, PartialEq)]
pub struct DocDrawing {
    pub bounds: [[f64; 2]; 2],
    pub paths: Vec<DocPath>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DocPath {
    pub points: Vec<[f64; 2]>,
    pub label: String,
    pub kind: u8,
    pub selected: bool,
    pub select: Option<UiAction>,
}
