//! The list as a printable page and as CSV. Both are written only where the person says, and never over a `.json` (a case).

use super::session::{margin_text, state_word, tally, time_text, Session};
use crate::gpu_viewer::editor::rollup::{Kind, Verdict};
use std::fmt::Write as _;
use std::path::Path;

/// Write `text`, refusing to replace anything that could be a case file.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        return Err("a report is never written over a .json file (case files are only read)".into());
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// One CSV field. Text that a spreadsheet would read as a formula is prefixed with `'`.
fn field(s: &str) -> String {
    let guarded = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// One line per case, in the table's order. Margins are numbers, so they are not prefixed.
pub fn csv(s: &Session) -> String {
    let mut out = String::from("Result,Case,Name,Workbench,Governing check,Margin,Checks met,Checks,Flags,Notes,Path\r\n");
    for r in s.sorted() {
        let e = r.result.as_ref().and_then(|x| x.as_ref().ok());
        let (met, of) = e.map_or((0, 0), tally);
        let governing = match &r.result {
            Some(Ok(e)) => e.governing.clone(),
            Some(Err(why)) => why.clone(),
            None => String::new(),
        };
        let margin = r.margin().map_or_else(String::new, |m| if m.is_finite() { format!("{m:.4}") } else { "unbounded".into() });
        let cells = [
            field(r.verdict().map_or("NOT RUN", Verdict::label)),
            field(&r.file_name()),
            field(e.map_or("", |e| e.name.as_str())),
            field(r.kind.map_or("", Kind::label)),
            field(&governing),
            margin,
            met.to_string(),
            of.to_string(),
            field(&r.flags.join("; ")),
            field(&e.map_or_else(String::new, |e| e.notes.join(" "))),
            field(&r.path.display().to_string()),
        ];
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}

const STYLE: &str = "body{font:12px/1.45 -apple-system,'Segoe UI',system-ui,sans-serif;color:#1d1a17;margin:28px}h1{font-size:20px;margin:0}h2{font-size:13px;margin:18px 0 4px}p{margin:2px 0;color:#5c534a}table{border-collapse:collapse;width:100%;margin:8px 0}th,td{border:1px solid #cfc6bc;padding:4px 7px;text-align:left;vertical-align:top}th{background:#f2ede7}td.n{text-align:right;white-space:nowrap;font-variant-numeric:tabular-nums}.FAIL{color:#a8321c;font-weight:700}.REVIEW,.UNREADABLE{color:#8a5a00;font-weight:700}.PASS{color:#2f6b1f;font-weight:700}section{break-inside:avoid}@media print{body{margin:0}}";

/// The printable report: the summary table, then every case's checks.
pub fn html(s: &Session) -> String {
    let rows = s.sorted();
    let mut o = format!("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Margin Summary</title><style>{STYLE}</style></head><body><h1>Margin Summary</h1>");
    let counts: Vec<String> = Verdict::ALL.iter().map(|&v| (v, rows.iter().filter(|r| r.verdict() == Some(v)).count())).filter(|(_, n)| *n > 0).map(|(v, n)| format!("{n} {}", v.label())).collect();
    let _ = write!(o, "<p>{} · {} cases: {}.</p>", time_text(std::time::SystemTime::now()), rows.len(), counts.join(", "));
    let waiting = rows.iter().filter(|r| r.result.is_none()).count();
    if waiting > 0 {
        let _ = write!(o, "<p class=\"REVIEW\">{waiting} of them had not been run when this was written.</p>");
    }
    o.push_str("<p>Each case was run again with its own workbench's solver. MS is the margin of safety that workbench states.</p>");
    o.push_str("<table><thead><tr><th>Result</th><th>Case</th><th>Workbench</th><th>Governing check</th><th>MS</th><th>Checks met</th><th>Flags</th></tr></thead><tbody>");
    for r in &rows {
        let e = r.result.as_ref().and_then(|x| x.as_ref().ok());
        let verdict = r.verdict().map_or("NOT RUN", Verdict::label);
        let governing = match &r.result {
            Some(Ok(e)) => e.governing.clone(),
            Some(Err(why)) => why.clone(),
            None => String::new(),
        };
        let met = e.map(tally).filter(|(_, of)| *of > 0).map_or_else(|| "—".into(), |(m, of)| format!("{m} / {of}"));
        let _ = write!(o, "<tr><td class=\"{verdict}\">{verdict}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{met}</td><td>{}</td></tr>", escape(&r.file_name()), r.kind.map_or("", Kind::label), escape(&governing), r.margin().map_or_else(|| "—".into(), margin_text), escape(&r.flags.join("; ")));
    }
    o.push_str("</tbody></table>");
    for r in &rows {
        let Some(Ok(e)) = &r.result else { continue };
        let title = if e.name.is_empty() { r.file_name() } else { format!("{} ({})", e.name, r.file_name()) };
        let _ = write!(o, "<section><h2>{}: <span class=\"{}\">{}</span></h2><p>{} · {}</p>", escape(&title), e.verdict.label(), e.verdict.label(), r.kind.map_or("", Kind::label), escape(&r.path.display().to_string()));
        for note in &e.notes {
            let _ = write!(o, "<p>{}</p>", escape(note));
        }
        if !e.checks.is_empty() {
            o.push_str("<table><thead><tr><th>Check</th><th>MS</th><th>Result</th><th>Note</th></tr></thead><tbody>");
            for c in &e.checks {
                let advisory = if c.advisory { " (outside the workbench's verdict)" } else { "" };
                let _ = write!(o, "<tr><td>{}{advisory}</td><td class=\"n\">{}</td><td>{}</td><td>{}</td></tr>", escape(&c.name), c.margin.map_or_else(|| "—".into(), margin_text), state_word(c.state), escape(&c.note));
            }
            o.push_str("</tbody></table>");
        }
        o.push_str("</section>");
    }
    if !s.skipped.is_empty() {
        let _ = write!(o, "<p>{} JSON file(s) in the folders were not case files and are not listed.</p>", s.skipped.len());
    }
    for note in &s.notes {
        let _ = write!(o, "<p>{}</p>", escape(note));
    }
    o.push_str("</body></html>\n");
    o
}
