use std::io::{IsTerminal as _, Write};
use std::time::Duration;

use anyhow::Result;

use super::findings::{Changes, Failure, Findings};
use crate::diagnostic::{Diagnostic, Severity};
use crate::style::{Style, duration, plural, reads_codes, thousands};

const MOST_CHANGED: usize = 20;
const MOST_REMAINING: usize = 10;
const CLEAR: &str = "\u{1b}[2J\u{1b}[3J\u{1b}[H";

#[derive(Debug, Clone, Copy)]
pub(super) struct Screen {
    style: Style,
    clears: bool,
}

#[derive(Debug, Default)]
pub(super) struct Summary {
    pub(super) changes: Changes,
    pub(super) failures: Vec<Failure>,
    pub(super) first: bool,
    pub(super) follows: bool,
    pub(super) moves: bool,
    pub(super) what: String,
    pub(super) took: Duration,
}

fn print(text: &[u8]) -> Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let mut out = std::io::stdout().lock();
    out.write_all(text)?;
    out.flush()?;
    Ok(())
}

impl Screen {
    pub(super) fn new() -> Self {
        Self {
            style: Style::stdout(),
            clears: std::io::stdout().is_terminal() && reads_codes(),
        }
    }

    pub(super) fn say(self, text: &str) -> Result<()> {
        print(format!("{}\n", self.style.dim(text)).as_bytes())
    }

    pub(super) fn show(self, summary: &Summary, findings: &Findings) -> Result<String> {
        let mut text = Vec::new();
        if self.clears {
            write!(text, "{CLEAR}")?;
        }
        summarize(&mut text, summary, findings, self.clears, self.style)?;
        print(&text)?;
        let text = String::from_utf8_lossy(&text);
        Ok(text.lines().last().unwrap_or_default().to_owned())
    }
}

fn list(
    out: &mut dyn Write,
    label: &str,
    found: &[&Diagnostic],
    most: usize,
    style: Style,
) -> Result<()> {
    for diagnostic in found.iter().take(most) {
        let level = match diagnostic.severity {
            Severity::Error => style.red("error"),
            Severity::Warn => style.yellow("warn"),
            Severity::Off => style.dim("off"),
        };
        let message = diagnostic.message.lines().next().unwrap_or_default();
        writeln!(
            out,
            "{label} {}:{}:{} {level} {message} {}",
            diagnostic.path,
            diagnostic.line,
            diagnostic.column,
            style.dim(&diagnostic.rule)
        )?;
    }
    if found.len() > most {
        writeln!(
            out,
            "{label} {}",
            style.dim(&format!("and {} more", thousands(found.len() - most)))
        )?;
    }
    Ok(())
}

fn summarize(
    out: &mut dyn Write,
    summary: &Summary,
    findings: &Findings,
    cleared: bool,
    style: Style,
) -> Result<()> {
    let remaining = findings.remaining();
    let changes = &summary.changes;
    let new: Vec<&Diagnostic> = changes.new.iter().collect();
    let fixed: Vec<&Diagnostic> = changes.fixed.iter().collect();
    let left: Vec<&Diagnostic> = remaining
        .iter()
        .copied()
        .filter(|known| !changes.new.contains(known))
        .collect();
    list(out, &style.red("new  "), &new, MOST_CHANGED, style)?;
    list(out, &style.green("fixed"), &fixed, MOST_CHANGED, style)?;
    if cleared || !summary.follows || summary.moves || !new.is_empty() || !fixed.is_empty() {
        list(out, &style.dim("left "), &left, MOST_REMAINING, style)?;
    }
    for failure in &summary.failures {
        let label = if failure.certain {
            style.red("error")
        } else {
            style.yellow("note ")
        };
        writeln!(
            out,
            "{label} {}",
            crate::style::visible_but_colored(&failure.message)
        )?;
    }
    let unchecked = findings.unchecked().len();
    let errors = remaining
        .iter()
        .filter(|known| known.severity == Severity::Error)
        .count();
    let mark = if errors > 0 || unchecked > 0 {
        style.red("✗")
    } else if remaining.is_empty() {
        style.green("✓")
    } else {
        style.yellow("!")
    };
    let mut counts = Vec::new();
    if !summary.first {
        counts.push(format!("{} new", thousands(new.len())));
        counts.push(format!("{} fixed", thousands(fixed.len())));
    }
    counts.push(format!("{} remaining", thousands(remaining.len())));
    let mut line = format!("{mark} {}", counts.join(", "));
    if !remaining.is_empty() {
        for part in [
            " (",
            &plural(errors, "error"),
            " and ",
            &plural(remaining.len() - errors, "warning"),
            ")",
        ] {
            line.push_str(part);
        }
    }
    if unchecked > 0 {
        line.push_str(&style.red(&format!(", {} not finished", plural(unchecked, "check"))));
    }
    writeln!(
        out,
        "{line} {}",
        style.dim(&format!("· {} in {}", summary.what, duration(summary.took)))
    )?;
    Ok(())
}
