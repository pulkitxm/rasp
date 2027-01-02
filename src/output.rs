use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;

use anyhow::Result;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde_json::json;

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{Outcome, ToolFailure};
use crate::lint_formats;
use crate::rules;
use crate::skipped::Skipped;
use crate::style::{Style, duration, plural, timing, visible, visible_lines};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Format {
    Pretty,
    Compact,
    Json,
    Sarif,
    Github,
    Junit,
    Gitlab,
    #[value(skip)]
    JsonLines,
    #[value(skip)]
    Rdjson,
    #[value(skip)]
    Azure,
    #[value(skip)]
    Agent,
    #[value(skip)]
    Checkstyle,
}

pub(crate) fn render(
    out: &mut dyn Write,
    format: Format,
    outcome: &Outcome,
    root: &str,
) -> Result<()> {
    match format {
        Format::Pretty => pretty(out, outcome, root, Style::stdout()),
        Format::Compact => {
            compact(out, outcome)?;
            tell_nothing()?;
            tell_left_out(root)
        }
        Format::Json => json_report(out, outcome, root),
        Format::Sarif => sarif(out, outcome, left_out_properties(Path::new(root))),
        Format::Github => {
            github(out, outcome, root)?;
            let mut shown = Vec::new();
            pretty(&mut shown, outcome, root, Style { color: false })?;
            out.write_all(&crate::audit::report::inert(&shown))?;
            Ok(())
        }
        Format::Junit => {
            junit(out, outcome)?;
            tell_nothing()?;
            tell_left_out(root)
        }
        Format::Gitlab => {
            gitlab(out, outcome)?;
            tell_nothing()?;
            tell_left_out(root)
        }
        Format::JsonLines => findings_only(out, outcome, root, lint_formats::json_lines),
        Format::Rdjson => findings_only(out, outcome, root, lint_formats::rdjson),
        Format::Azure => findings_only(out, outcome, root, lint_formats::azure),
        Format::Agent => findings_only(out, outcome, root, lint_formats::agent),
        Format::Checkstyle => findings_only(out, outcome, root, lint_formats::checkstyle),
    }
}

fn findings_only(
    out: &mut dyn Write,
    outcome: &Outcome,
    root: &str,
    write: fn(&mut dyn Write, &Outcome) -> Result<()>,
) -> Result<()> {
    write(out, outcome)?;
    out.flush()?;
    tell_skipped(&outcome.skipped)?;
    tell_nothing()?;
    tell_left_out(root)
}

pub(crate) fn render_quiet(
    out: &mut dyn Write,
    format: Format,
    outcome: &Outcome,
    root: &str,
) -> Result<()> {
    match format {
        Format::Pretty | Format::Compact => counts(out, outcome, Style::stdout()),
        Format::Github => {
            github(out, outcome, root)?;
            counts(out, outcome, Style { color: false })
        }
        Format::Json
        | Format::Sarif
        | Format::Junit
        | Format::Gitlab
        | Format::JsonLines
        | Format::Rdjson
        | Format::Azure
        | Format::Agent
        | Format::Checkstyle => render(out, format, outcome, root),
    }
}

fn severity_word(style: Style, severity: Severity) -> String {
    match severity {
        Severity::Error => style.red("error"),
        Severity::Warn => style.yellow("warn "),
        Severity::Off => style.dim("off  "),
    }
}

pub(crate) fn pretty(
    out: &mut dyn Write,
    outcome: &Outcome,
    root: &str,
    style: Style,
) -> Result<()> {
    findings(out, outcome, style)?;
    summary(out, outcome, root, style)
}

fn first_chars(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let end = text.char_indices().nth(most).map(|(at, _)| at);
    end.and_then(|end| text.get(..end)).unwrap_or(text)
}

pub(crate) fn findings(out: &mut dyn Write, outcome: &Outcome, style: Style) -> Result<()> {
    let mut by_file: BTreeMap<&str, Vec<&Diagnostic>> = BTreeMap::new();
    for diagnostic in &outcome.diagnostics {
        by_file
            .entry(diagnostic.path.as_str())
            .or_default()
            .push(diagnostic);
    }
    let bar = style.dim("│");
    for (path, diagnostics) in &by_file {
        writeln!(out, "{}", style.underline(&style.bold(&visible(path))))?;
        for d in diagnostics {
            let position = format!("{}:{}", d.line, d.column);
            let fix = match (d.fixable, d.unsafe_fix) {
                (true, true) => style.dim(" (fixable with --unsafe-fixes)"),
                (true, false) => style.dim(" (fixable)"),
                (false, _) => String::new(),
            };
            writeln!(
                out,
                "  {:>8}  {}  {}{}  {}",
                style.dimmed(position.into()),
                severity_word(style, d.severity),
                visible_lines(&d.message),
                fix,
                style.dimmed(visible(&d.rule))
            )?;
            if let Some(source) = d.source.as_deref().filter(|s| !s.trim().is_empty()) {
                let trimmed = source.trim_start();
                let before = source.get(..source.len() - trimmed.len()).unwrap_or("");
                let indent = before.chars().count();
                let shown = first_chars(trimmed, 100);
                let shown = style.dimmed(visible(shown));
                writeln!(out, "  {bar:>8}  {shown}")?;
                let caret_at = d.column.saturating_sub(1).saturating_sub(indent);
                let width = if d.end_line == d.line {
                    d.end_column.saturating_sub(d.column).clamp(1, 60)
                } else {
                    1
                };
                if caret_at < 100 {
                    writeln!(
                        out,
                        "  {bar:>8}  {}{}",
                        " ".repeat(caret_at),
                        style.red(&"^".repeat(width))
                    )?;
                }
            }
        }
        writeln!(out)?;
    }
    Ok(())
}

pub(crate) fn summary(
    out: &mut dyn Write,
    outcome: &Outcome,
    root: &str,
    style: Style,
) -> Result<()> {
    counts(out, outcome, style)?;
    skipped(out, outcome, root, style)?;
    writeln!(
        out,
        "{}",
        timing(
            style,
            &format!("Checked {}", plural(outcome.files_checked, "file")),
            outcome.duration
        )
    )?;
    Ok(())
}

pub(crate) fn skipped(
    out: &mut dyn Write,
    outcome: &Outcome,
    root: &str,
    style: Style,
) -> Result<()> {
    if !outcome.skipped.is_empty() {
        writeln!(
            out,
            "{}",
            style.dim(&crate::skipped::line(&outcome.skipped))
        )?;
    }
    let of_spell = |file: &&Skipped| crate::skipped::is_left_out_by_spell(file);
    first_of_each_reason(out, outcome.skipped.iter().filter(of_spell), style)?;
    left_out(out, root, style)
}

fn left_out_by_the_project(out: &mut dyn Write, skipped: &[Skipped], style: Style) -> Result<()> {
    let is_left_out = |file: &&Skipped| {
        file.said && crate::skipped::is_left_out_by_project(file)
            || crate::skipped::is_left_out_by_a_table(file)
    };
    first_of_each_reason(out, skipped.iter().filter(is_left_out), style)
}

fn first_of_each_reason<'f>(
    out: &mut dyn Write,
    skipped: impl Iterator<Item = &'f Skipped>,
    style: Style,
) -> Result<()> {
    let mut by_reason: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for file in skipped {
        by_reason.entry(&file.reason).or_default().push(&file.path);
    }
    for (reason, paths) in by_reason {
        let first = paths.first().copied().unwrap_or("");
        let more = match paths.len().saturating_sub(1) {
            0 => String::new(),
            more => format!(
                ", and so {} {more} more",
                if more == 1 { "is" } else { "are" }
            ),
        };
        writeln!(
            out,
            "{}",
            style.dim(&visible_lines(&format!(
                "{} {reason}{more}",
                visible(first)
            )))
        )?;
    }
    Ok(())
}

pub(crate) fn left_out(out: &mut dyn Write, root: &str, style: Style) -> Result<()> {
    if let Some(line) = crate::left_out::line(Path::new(root)) {
        writeln!(out, "{}", style.dim(&visible(&line)))?;
    }
    if let Some(line) = crate::left_out::no_linter::line() {
        writeln!(out, "{}", style.dim(&visible(&line)))?;
    }
    Ok(())
}

fn nothing_line() -> String {
    crate::left_out::by::nothing().map_or_else(
        || "no file was checked".to_owned(),
        |nothing| visible(nothing.message()).into_owned(),
    )
}

pub(crate) fn nothing(out: &mut dyn Write, style: Style) -> Result<()> {
    if crate::left_out::by::nothing().is_some() {
        writeln!(out, "{} {}", style.yellow("!"), nothing_line())?;
    }
    Ok(())
}

pub(crate) fn tell_nothing() -> Result<()> {
    if crate::left_out::by::nothing().is_some() {
        writeln!(std::io::stderr().lock(), "warning: {}", nothing_line())?;
    }
    Ok(())
}

fn fixable(found: &[Diagnostic]) -> Option<String> {
    let count = |unsafe_fix| {
        let is_counted = |d: &&Diagnostic| d.fixable && d.unsafe_fix == unsafe_fix;
        found.iter().filter(is_counted).count()
    };
    match (count(false), count(true)) {
        (0, 0) => None,
        (safe, 0) => Some(format!("{safe} fixable with --fix")),
        (0, more) => Some(format!("{more} fixable with --fix --unsafe-fixes")),
        (safe, more) => Some(format!(
            "{safe} fixable with --fix, {more} more with --fix --unsafe-fixes"
        )),
    }
}

pub(crate) fn counts(out: &mut dyn Write, outcome: &Outcome, style: Style) -> Result<()> {
    let errors = outcome.count(Severity::Error);
    let warnings = outcome.count(Severity::Warn);
    if outcome.fixes_applied > 0 {
        writeln!(
            out,
            "{} fixed {} in {}",
            style.passed(!outcome.skipped.is_empty()),
            plural(outcome.fixes_applied, "problem"),
            plural(outcome.files_fixed, "file")
        )?;
    } else if outcome.files_fixed > 0 {
        let mark = style.passed(!outcome.skipped.is_empty());
        writeln!(out, "{mark} fixed {}", plural(outcome.files_fixed, "file"))?;
    }
    if errors + warnings == 0 {
        if outcome.failed.is_empty() {
            let mark = if outcome.files_checked == 0 && outcome.skipped.is_empty() {
                style.yellow("!")
            } else {
                style.passed(!outcome.skipped.is_empty())
            };
            let verdict = if outcome.files_checked == 0 {
                format!("{mark} {}", nothing_line())
            } else if outcome.skipped.is_empty() {
                format!("{mark} no problems")
            } else {
                format!(
                    "{mark} no problems, {} skipped",
                    plural(outcome.skipped.len(), "file")
                )
            };
            writeln!(out, "{verdict}")?;
        }
    } else {
        let mark = if errors > 0 {
            style.red("✗")
        } else {
            style.yellow("!")
        };
        let mut line = format!(
            "{mark} {} and {} in {}",
            plural(errors, "error"),
            plural(warnings, "warning"),
            plural(outcome.files_with_problems(), "file")
        );
        if let Some(fixable) = fixable(&outcome.diagnostics) {
            line.push_str(&style.dim(&format!(" · {fixable}")));
        }
        writeln!(out, "{line}")?;
    }
    if !outcome.failed.is_empty() {
        writeln!(
            out,
            "{} incomplete: {}",
            style.red("✗"),
            crate::engine::describe(&outcome.failed)
        )?;
    }
    Ok(())
}

fn compact(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    for d in &outcome.diagnostics {
        writeln!(
            out,
            "{}:{}:{}: {} [{}] {}",
            visible(&d.path),
            d.line,
            d.column,
            d.severity.label(),
            visible(&d.rule),
            visible_lines(&d.message)
        )?;
    }
    let mut line = format!(
        "{}, {}, {}, {}",
        plural(outcome.count(Severity::Error), "error"),
        plural(outcome.count(Severity::Warn), "warning"),
        plural(outcome.files_checked, "file"),
        duration(outcome.duration)
    );
    if !outcome.skipped.is_empty() {
        _ = write!(
            line,
            ", {} skipped ({})",
            crate::skipped::count(&outcome.skipped),
            crate::skipped::by_reason(&outcome.skipped)
        );
    }
    if !outcome.failed.is_empty() {
        _ = write!(
            line,
            ", incomplete: {}",
            crate::engine::describe(&outcome.failed)
        );
    }
    writeln!(out, "{line}")?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JsonReport<'a> {
    version: &'a str,
    root: String,
    files_checked: usize,
    duration_ms: f64,
    summary: serde_json::Value,
    failed: &'a [ToolFailure],
    skipped: &'a [Skipped],
    left_out: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    partly_left_out: Vec<crate::left_out::Partly>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    without_linter: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    no_file_checked: Option<crate::left_out::by::Nothing>,
    diagnostics: &'a [Diagnostic],
}

fn json_report(out: &mut dyn Write, outcome: &Outcome, root: &str) -> Result<()> {
    let (left_out, partly_left_out) = crate::left_out::wholly_and_partly(Path::new(root));
    let report = JsonReport {
        version: env!("CARGO_PKG_VERSION"),
        root: crate::slash::path(Path::new(root)),
        files_checked: outcome.files_checked,
        duration_ms: outcome.duration.as_secs_f64() * 1000.0,
        summary: json!({
            "errors": outcome.count(Severity::Error),
            "warnings": outcome.count(Severity::Warn),
            "fixable": outcome.diagnostics.iter().filter(|d| d.fixable).count(),
            "filesFixed": outcome.files_fixed,
            "fixesApplied": (outcome.fixes_applied > 0 || outcome.files_fixed == 0)
                .then_some(outcome.fixes_applied),
            "complete": outcome.failed.is_empty(),
        }),
        failed: &outcome.failed,
        skipped: &outcome.skipped,
        left_out,
        partly_left_out,
        without_linter: crate::left_out::no_linter::counts(),
        no_file_checked: crate::left_out::by::nothing(),
        diagnostics: &outcome.diagnostics,
    };
    serde_json::to_writer_pretty(&mut *out, &report)?;
    writeln!(out)?;
    Ok(())
}

const URI_KEPT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'/');

pub(crate) fn uri(path: &str) -> String {
    let encoded = utf8_percent_encode(path, URI_KEPT);
    if path.starts_with('/') {
        format!("file://{encoded}")
    } else if Path::new(path).is_absolute() {
        format!("file:///{encoded}")
    } else {
        encoded.to_string()
    }
}

fn sarif_rule(id: &str) -> serde_json::Value {
    let documented = rules::meta(id)
        .map(|meta| (meta.summary, format!("rules/{id}")))
        .or_else(|| crate::i18n::rule_summary(id).map(|summary| (summary, "i18n".to_owned())));
    match documented {
        Some((summary, page)) => json!({
            "id": id,
            "shortDescription": { "text": summary },
            "helpUri": format!("https://rasp.pulkit.page/docs/{page}/"),
        }),
        None if id.starts_with("custom/") => json!({
            "id": id,
            "shortDescription": { "text": "Custom rule from rasp.toml" },
        }),
        None => json!({ "id": id, "shortDescription": { "text": id } }),
    }
}

fn left_out_properties(root: &Path) -> Option<serde_json::Value> {
    let mut properties = serde_json::Map::new();
    let (left_out, partly) = crate::left_out::wholly_and_partly(root);
    if !left_out.is_empty() {
        drop(properties.insert("leftOut".to_owned(), json!(left_out)));
    }
    if !partly.is_empty() {
        drop(properties.insert("partlyLeftOut".to_owned(), json!(partly)));
    }
    if let Some(nothing) = crate::left_out::by::nothing() {
        drop(properties.insert("noFileChecked".to_owned(), json!(nothing)));
    }
    (!properties.is_empty()).then(|| json!(properties))
}

fn sarif(
    out: &mut dyn Write,
    outcome: &Outcome,
    properties: Option<serde_json::Value>,
) -> Result<()> {
    let mut rule_ids: Vec<&str> = outcome
        .diagnostics
        .iter()
        .map(|d| d.rule.as_str())
        .collect();
    rule_ids.sort_unstable();
    rule_ids.dedup();
    let rules_json: Vec<_> = rule_ids.iter().map(|id| sarif_rule(id)).collect();
    let report = Sarif {
        schema: "https://json.schemastore.org/sarif-2.1.0.json",
        version: "2.1.0",
        runs: [SarifRun {
            tool: json!({ "driver": { "name": "rasp", "version": env!("CARGO_PKG_VERSION"), "informationUri": "https://rasp.pulkit.page", "rules": rules_json } }),
            invocations: json!([{
                "executionSuccessful": outcome.failed.is_empty(),
                "toolExecutionNotifications": outcome.failed.iter().map(|failure| json!({
                    "level": "error",
                    "message": { "text": failure.message },
                    "properties": { "tool": failure.tool, "problem": failure.problem },
                })).chain(outcome.skipped.iter().map(|file| json!({
                    "level": "note",
                    "message": { "text": format!("skipped {}: {}", file.path, file.reason) },
                    "locations": [{ "physicalLocation": {
                        "artifactLocation": { "uri": uri(&file.path) },
                    }}],
                }))).collect::<Vec<_>>(),
            }]),
            results: Each(&outcome.diagnostics, sarif_result),
            properties,
        }],
    };
    serde_json::to_writer_pretty(&mut *out, &report)?;
    writeln!(out)?;
    Ok(())
}

struct Each<'a, T>(&'a [T], fn(&T) -> serde_json::Value);

impl<T> Serialize for Each<'_, T> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_seq(self.0.iter().map(self.1))
    }
}

#[derive(Serialize)]
struct Sarif<'a> {
    #[serde(rename = "$schema")]
    schema: &'a str,
    version: &'a str,
    runs: [SarifRun<'a>; 1],
}

#[derive(Serialize)]
struct SarifRun<'a> {
    tool: serde_json::Value,
    invocations: serde_json::Value,
    results: Each<'a, Diagnostic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    properties: Option<serde_json::Value>,
}

fn sarif_region(d: &Diagnostic) -> serde_json::Value {
    let (line, column) = (d.line.max(1), d.column.max(1));
    let end_line = d.end_line.max(line);
    let first_end = if end_line == line { column + 1 } else { 1 };
    json!({
        "startLine": line,
        "startColumn": column,
        "endLine": end_line,
        "endColumn": d.end_column.max(first_end),
    })
}

fn sarif_result(d: &Diagnostic) -> serde_json::Value {
    json!({
        "ruleId": d.rule,
        "level": if d.severity == Severity::Error { "error" } else { "warning" },
        "message": { "text": d.message },
        "locations": [{ "physicalLocation": {
            "artifactLocation": { "uri": uri(&d.path) },
            "region": sarif_region(d)
        }}]
    })
}

fn escape_data(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn escape_property(text: &str) -> String {
    escape_data(text).replace(':', "%3A").replace(',', "%2C")
}

pub(crate) fn annotations(out: &mut dyn Write, diagnostics: &[Diagnostic]) -> Result<()> {
    for d in diagnostics {
        let kind = if d.severity == Severity::Error {
            "error"
        } else {
            "warning"
        };
        writeln!(
            out,
            "::{kind} file={},line={},col={},endLine={},endColumn={},title={}::{}",
            escape_property(&d.path),
            d.line,
            d.column,
            d.end_line,
            d.end_column,
            escape_property(&format!("rasp {}", d.rule)),
            escape_data(&d.message)
        )?;
    }
    Ok(())
}

pub(crate) fn annotation(
    out: &mut dyn Write,
    kind: &str,
    title: &str,
    message: &str,
) -> Result<()> {
    writeln!(
        out,
        "::{kind} title={}::{}",
        escape_property(title),
        escape_data(message)
    )?;
    Ok(())
}

pub(crate) fn append_step_summary(markdown: &str) -> Result<()> {
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)?;
        file.write_all(markdown.as_bytes())?;
    }
    Ok(())
}

pub(crate) fn github(out: &mut dyn Write, outcome: &Outcome, root: &str) -> Result<()> {
    let summary = github_summary(outcome)?;
    crate::github::annotate(
        out,
        &crate::github::command_name(),
        &outcome.diagnostics,
        Path::new(root),
        &summary,
        !outcome.failed.is_empty(),
    )?;
    for failure in &outcome.failed {
        annotation(
            out,
            "error",
            &format!(
                "rasp {}",
                crate::engine::describe(std::slice::from_ref(failure))
            ),
            &failure.message,
        )?;
    }
    append_step_summary(&summary)
}

fn github_summary(outcome: &Outcome) -> Result<String> {
    let mut table = String::from("### rasp\n\n");
    writeln!(
        table,
        "{}, {} across {}, checked {} in {}\n",
        plural(outcome.count(Severity::Error), "error"),
        plural(outcome.count(Severity::Warn), "warning"),
        plural(outcome.files_with_problems(), "file"),
        plural(outcome.files_checked, "file"),
        duration(outcome.duration)
    )?;
    if !outcome.failed.is_empty() {
        writeln!(
            table,
            "Incomplete: {}\n",
            crate::engine::describe(&outcome.failed)
        )?;
    }
    if !outcome.skipped.is_empty() {
        writeln!(table, "{}\n", crate::skipped::line(&outcome.skipped))?;
    }
    let mut per_rule: BTreeMap<&str, usize> = BTreeMap::new();
    for d in &outcome.diagnostics {
        *per_rule.entry(d.rule.as_str()).or_default() += 1;
    }
    if !per_rule.is_empty() {
        table.push_str("| Rule | Findings |\n| --- | --- |\n");
        for (rule, count) in per_rule {
            writeln!(table, "| `{rule}` | {count} |")?;
        }
    }
    Ok(table)
}

pub(crate) fn xml_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\t' | '\n' | '\r' => escaped.push(c),
            c if c.is_control() => {}
            c => escaped.push(c),
        }
    }
    escaped
}

pub(crate) fn diagnostic_line(d: &Diagnostic) -> String {
    format!(
        "{}:{}:{}: {} [{}] {}",
        visible(&d.path),
        d.line,
        d.column,
        d.severity.label(),
        visible(&d.rule),
        visible_lines(&d.message)
    )
}

fn junit(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    let mut by_file: BTreeMap<&str, Vec<&Diagnostic>> = BTreeMap::new();
    for d in &outcome.diagnostics {
        by_file.entry(d.path.as_str()).or_default().push(d);
    }
    let seconds = outcome.duration.as_secs_f64();
    let failures = by_file
        .values()
        .filter(|ds| ds.iter().any(|d| d.severity == Severity::Error))
        .count();
    let errors = outcome.failed.len();
    let skipped_files: Vec<&Skipped> = outcome
        .skipped
        .iter()
        .filter(|file| !by_file.contains_key(file.path.as_str()))
        .collect();
    let skipped = skipped_files.len();
    let checked = by_file.len() + errors;
    let tests = checked.max(1) + skipped;
    writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#)?;
    writeln!(
        out,
        r#"<testsuites name="rasp" tests="{tests}" failures="{failures}" errors="{errors}" time="{seconds:.3}">"#
    )?;
    writeln!(
        out,
        r#"  <testsuite name="rasp" tests="{tests}" failures="{failures}" errors="{errors}" skipped="{skipped}" time="{seconds:.3}">"#
    )?;
    for failure in &outcome.failed {
        let tool = xml_escape(&failure.tool);
        writeln!(out, r#"    <testcase classname="rasp" name="{tool}">"#)?;
        writeln!(
            out,
            r#"      <error message="{}" type="rasp">{}</error>"#,
            xml_escape(&crate::engine::describe(std::slice::from_ref(failure))),
            xml_escape(&failure.message)
        )?;
        writeln!(out, "    </testcase>")?;
    }
    for file in skipped_files {
        let path = xml_escape(&file.path);
        writeln!(
            out,
            r#"    <testcase classname="rasp" name="{path}" file="{path}"><skipped message="{}"/></testcase>"#,
            xml_escape(&file.reason)
        )?;
    }
    if by_file.is_empty() && errors == 0 {
        writeln!(
            out,
            r#"    <testcase classname="rasp" name="{} files checked" time="{seconds:.3}"/>"#,
            outcome.files_checked
        )?;
    }
    for (path, diagnostics) in &by_file {
        let path = xml_escape(path);
        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        writeln!(
            out,
            r#"    <testcase classname="rasp" name="{path}" file="{path}">"#
        )?;
        let end = if errors > 0 {
            write!(
                out,
                r#"      <failure message="{}" type="rasp">"#,
                format_args!("{} in {path}", plural(errors, "error"))
            )?;
            "</failure>"
        } else {
            write!(out, "      <system-out>")?;
            "</system-out>"
        };
        for (index, d) in diagnostics.iter().enumerate() {
            let between = if index > 0 { "\n" } else { "" };
            write!(out, "{between}{}", xml_escape(&diagnostic_line(d)))?;
        }
        writeln!(out, "{end}")?;
        writeln!(out, "    </testcase>")?;
    }
    writeln!(out, "  </testsuite>")?;
    writeln!(out, "</testsuites>")?;
    Ok(())
}

pub(crate) fn fingerprint(d: &Diagnostic) -> String {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    for part in [
        d.rule.as_str(),
        d.path.as_str(),
        &d.line.to_string(),
        &d.column.to_string(),
        d.message.split(" (not fixed: ").next().unwrap_or(""),
    ] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hex(&hasher.finalize())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        _ = write!(text, "{byte:02x}");
    }
    text
}

fn gitlab_item(d: &Diagnostic) -> serde_json::Value {
    json!({
        "description": format!("{}: {}", d.rule, d.message),
        "check_name": d.rule,
        "fingerprint": fingerprint(d),
        "severity": if d.severity == Severity::Error { "major" } else { "minor" },
        "location": {
            "path": d.path,
            "lines": { "begin": d.line, "end": d.end_line.max(d.line) },
        },
    })
}

fn gitlab_failure(failure: &ToolFailure) -> serde_json::Value {
    let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
    sha2::Digest::update(&mut hasher, failure.tool.as_bytes());
    sha2::Digest::update(&mut hasher, [0]);
    sha2::Digest::update(&mut hasher, failure.message.as_bytes());
    json!({
        "description": failure.message,
        "check_name": format!("{} incomplete", failure.tool),
        "fingerprint": hex(&sha2::Digest::finalize(hasher)),
        "severity": "blocker",
        "location": { "path": ".", "lines": { "begin": 1 } },
    })
}

pub(crate) fn gitlab_value(
    diagnostics: &[Diagnostic],
    failed: &[ToolFailure],
) -> serde_json::Value {
    let found = diagnostics.iter().map(gitlab_item);
    found.chain(failed.iter().map(gitlab_failure)).collect()
}

struct Gitlab<'a>(&'a Outcome);

impl Serialize for Gitlab<'_> {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        let found = self.0.diagnostics.iter().map(gitlab_item);
        serializer.collect_seq(found.chain(self.0.failed.iter().map(gitlab_failure)))
    }
}

pub(crate) fn tell_left_out(root: &str) -> Result<()> {
    if let Some(line) = crate::left_out::line(Path::new(root)) {
        writeln!(std::io::stderr().lock(), "{}", visible(&line))?;
    }
    if let Some(line) = crate::left_out::no_linter::line() {
        writeln!(std::io::stderr().lock(), "{}", visible(&line))?;
    }
    Ok(())
}

pub(crate) fn tell_skipped(skipped: &[Skipped]) -> std::io::Result<()> {
    if skipped.is_empty() {
        return Ok(());
    }
    writeln!(
        std::io::stderr().lock(),
        "{}",
        crate::skipped::line(skipped)
    )
}

fn gitlab(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    serde_json::to_writer_pretty(&mut *out, &Gitlab(outcome))?;
    writeln!(out)?;
    out.flush()?;
    tell_skipped(&outcome.skipped)?;
    Ok(())
}

pub(crate) fn sarif_value(
    diagnostics: Vec<Diagnostic>,
    failed: Vec<ToolFailure>,
) -> serde_json::Value {
    let mut buffer = Vec::new();
    let outcome = Outcome {
        diagnostics,
        failed,
        ..Outcome::default()
    };
    if sarif(&mut buffer, &outcome, None).is_err() {
        return serde_json::Value::Null;
    }
    serde_json::from_slice(&buffer).unwrap_or(serde_json::Value::Null)
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Others {
    pub(crate) changed: usize,
    pub(crate) failed: usize,
    pub(crate) files: usize,
    pub(crate) duration: std::time::Duration,
}

pub(crate) fn fmt_report(
    out: &mut dyn Write,
    report: &crate::fmt::Report,
    root: &str,
    others: Others,
    check: bool,
    style: Style,
) -> Result<()> {
    for changed in &report.changed {
        if let Some(reason) = changed.kept {
            writeln!(
                out,
                "{} {}  {}",
                style.dim("needs formatting"),
                style.bold(&visible(&changed.path)),
                style.dim(reason)
            )?;
            continue;
        }
        let verb = if check { "would reformat" } else { "formatted" };
        writeln!(
            out,
            "{} {}  {} {}",
            style.dim(verb),
            style.bold(&visible(&changed.path)),
            style.green(&format!("+{}", changed.added)),
            style.red(&format!("-{}", changed.removed))
        )?;
    }
    for failed in &report.failed {
        let (gap, reason) = failed.after_the_path("  ");
        writeln!(
            out,
            "{} {}{}{}",
            style.red("failed"),
            style.bold(&visible(&failed.path)),
            gap,
            style.dim(&visible_lines(reason))
        )?;
    }
    let changed = report.changed.len() + others.changed;
    let failed = report.failed.len() + report.more_failed + others.failed;
    let mark = if failed > 0 || (check && changed > 0) {
        style.red("✗")
    } else {
        style.passed(!report.skipped.is_empty())
    };
    let mut line = if check {
        let verb = if changed == 1 { "needs" } else { "need" };
        format!("{mark} {} {verb} formatting", plural(changed, "file"))
    } else {
        format!("{mark} formatted {}", plural(changed, "file"))
    };
    if failed > 0 {
        _ = write!(line, ", {} could not be formatted", plural(failed, "file"));
    }
    let missing = crate::engine::say_problems(report.failed.iter().filter_map(|f| f.missing));
    if !missing.is_empty() {
        let is_only_reason =
            others.failed == 0 && report.failed.iter().all(|failed| failed.missing.is_some());
        let before = if is_only_reason { " because " } else { "; " };
        _ = write!(line, "{before}{missing}");
    }
    if !report.skipped.is_empty() {
        _ = write!(
            line,
            ", {} skipped ({})",
            crate::skipped::count(&report.skipped),
            crate::skipped::by_reason(&report.skipped)
        );
    }
    writeln!(out, "{line}")?;
    nothing(out, style)?;
    left_out_by_the_project(out, &report.skipped, style)?;
    left_out(out, root, style)?;
    writeln!(
        out,
        "{} {}",
        style.dim(&format!(
            "Scanned {} in",
            plural(report.files + others.files, "file")
        )),
        style.bold(&style.cyan(&duration(report.duration + others.duration)))
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_line_is_cut_between_characters() {
        let long = "\u{e9}a".repeat(80);
        for text in ["", "short", &"a".repeat(100), &"a".repeat(101), &long] {
            let slow: String = text.chars().take(100).collect();
            assert_eq!(super::first_chars(text, 100), slow);
        }
    }
}
