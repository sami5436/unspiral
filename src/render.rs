use std::fmt::Write;

use crate::english::phrases;
use crate::lex::{Error, Span};
use crate::parse::Parsed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Plain,
    Ansi,
}

const STEPS: [&str; 6] = ["1;36", "1;33", "1;35", "1;32", "1;34", "1;31"];

impl Palette {
    pub fn paint(self, code: &str, text: &str) -> String {
        match self {
            Palette::Ansi if !text.is_empty() => format!("\x1b[{code}m{text}\x1b[0m"),
            _ => text.into(),
        }
    }
}

/// Draws the declaration with one row per step, in the order you read them.
pub fn diagram(src: &str, parsed: &Parsed, palette: Palette) -> String {
    let mut rows: Vec<Vec<Span>> = Vec::new();
    if parsed.decl.name.is_some() {
        rows.push(parsed.name_spans.clone());
    }
    rows.extend(parsed.layer_spans.iter().map(|span| vec![span.clone()]));
    rows.push(parsed.base_spans.clone());

    let width = src.len();
    let step_at = |col: usize| rows.iter().position(|spans| spans.iter().any(|s| s.contains(&col)));
    let mut out = String::from("  ");
    for (col, c) in src.char_indices() {
        let c = c.to_string();
        out += &step_at(col).map_or(c.clone(), |step| palette.paint(STEPS[step % STEPS.len()], &c));
    }
    out.push('\n');
    for (step, (spans, phrase)) in rows.iter().zip(phrases(&parsed.decl)).enumerate() {
        let marks: String = (0..width)
            .map(|col| if spans.iter().any(|s| s.contains(&col)) { '─' } else { ' ' })
            .collect();
        let color = STEPS[step % STEPS.len()];
        let _ = writeln!(out, "  {}   {phrase}", palette.paint(color, &marks));
    }
    out
}

/// Points at the part of `src` that was rejected.
pub fn error_report(src: &str, error: &Error, palette: Palette) -> String {
    let pad = " ".repeat(src[..error.span.start.min(src.len())].chars().count());
    let marks = "^".repeat(src.get(error.span.clone()).map_or(1, |s| s.chars().count().max(1)));
    let mut out = format!(
        "{}: {}\n  {src}\n  {pad}{}\n",
        palette.paint("1;31", "error"),
        error.message,
        palette.paint("1;31", &marks)
    );
    if let Some(help) = &error.help {
        let _ = writeln!(out, "{}: {help}", palette.paint("1;36", "help"));
    }
    out
}
