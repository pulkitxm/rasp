use std::fmt::Write as _;
use std::io::Write;

use anyhow::Result;

use super::outcome::{Left, Repair, State, Treatment, fixes};
use crate::audit::budget::{format_score, metric_label};
use crate::audit::summary::Change;
use crate::style::{Style, plural};

fn at(repair: &Repair) -> String {
    format!("{}:{}", repair.file, repair.line)
}

fn reach(repair: &Repair) -> String {
    if repair.pages > 1 {
        format!(" on {}", plural(repair.pages, "page"))
    } else {
        String::new()
    }
}

fn told(repair: &Repair) -> String {
    let reason = repair
        .reason
        .as_ref()
        .and_then(|reason| reason.lines().next())
        .map_or_else(String::new, |reason| format!(", undone: {reason}"));
    format!("{}{}{reason}", repair.message, reach(repair))
}

fn left_line(left: &Left) -> String {
    let mut text = left.reason.clone();
    let pages = left.pages.len() + left.more_pages;
    if let Some(first) = left.pages.first() {
        _ = write!(text, ", on {first}");
        if pages > 1 {
            _ = write!(text, " and {} more", pages - 1);
        }
    }
    if !left.places.is_empty() {
        let places: Vec<String> = left
            .places
            .iter()
            .take(3)
            .map(|place| format!("{}:{}", place.file, place.line))
            .collect();
        _ = write!(text, " ({})", places.join(", "));
    }
    if !left.todo.is_empty() {
        _ = write!(text, ". {}", left.todo);
    }
    text
}

fn change_line(change: &Change) -> String {
    format!(
        "{} {} [{}] {} to {}",
        metric_label(&change.key),
        change.target,
        change.form_factor.name(),
        format_score(change.before),
        format_score(change.now)
    )
}

pub(crate) fn headline(treatment: &Treatment) -> String {
    let left: usize = treatment.left.iter().map(|left| left.findings).sum();
    let undone = treatment.count(State::Undone);
    let mut text = if treatment.dry_run {
        format!("{} to make", fixes(treatment.count(State::Planned)))
    } else {
        format!("{} made and checked", fixes(treatment.count(State::Fixed)))
    };
    if undone > 0 {
        _ = write!(text, ", {undone} undone");
    }
    _ = write!(text, ", {} not fixed", plural(left, "finding"));
    text
}

pub(crate) fn pretty(
    out: &mut dyn Write,
    treatment: &Treatment,
    style: Style,
    most: usize,
) -> Result<()> {
    writeln!(out)?;
    for repair in treatment.repairs.iter().take(most) {
        let mark = match repair.state {
            State::Planned => style.yellow("fix   "),
            State::Fixed => style.green("fixed "),
            State::Undone => style.red("undone"),
        };
        writeln!(
            out,
            "{mark} {} {} {}",
            style.cyan(&at(repair)),
            style.dim(&repair.rule),
            told(repair)
        )?;
    }
    for left in treatment.left.iter().take(most) {
        writeln!(
            out,
            "{} {} {}",
            style.dim("left  "),
            style.dim(&left.rule),
            left_line(left)
        )?;
    }
    let more =
        treatment.repairs.len().saturating_sub(most) + treatment.left.len().saturating_sub(most);
    if more > 0 {
        writeln!(
            out,
            "{}",
            style.dim(&format!("and {more} more; --format json has all of them"))
        )?;
    }
    for change in treatment.scores.iter().take(most) {
        writeln!(out, "{} {}", style.dim("score "), change_line(change))?;
    }
    if !treatment.diff.is_empty() {
        writeln!(out)?;
        for line in treatment.diff.lines() {
            let line = match line.as_bytes().first() {
                Some(b'+') => style.green(line),
                Some(b'-') => style.red(line),
                _ => line.to_owned(),
            };
            writeln!(out, "{line}")?;
        }
    }
    writeln!(out, "{}", headline(treatment))?;
    Ok(())
}

pub(crate) fn lines(treatment: &Treatment) -> Vec<(&'static str, String)> {
    let mut lines: Vec<(&'static str, String)> = treatment
        .repairs
        .iter()
        .map(|repair| {
            let word = match repair.state {
                State::Planned => "to fix",
                State::Fixed => "fixed",
                State::Undone => "undone",
            };
            (
                word,
                format!("{} {}: {}", at(repair), repair.rule, told(repair)),
            )
        })
        .collect();
    lines.extend(
        treatment
            .left
            .iter()
            .map(|left| ("not fixed", format!("{}: {}", left.rule, left_line(left)))),
    );
    lines.extend(
        treatment
            .scores
            .iter()
            .map(|change| ("score", change_line(change))),
    );
    lines
}
