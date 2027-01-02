use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::Path;

use anyhow::Result;
use serde_json::{Value, json};

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{Outcome, Problem, ToolFailure};
use crate::fmt::Report;
use crate::left_out::by;
use crate::output::{self, Format};
use crate::ruff_capture::Captured;
use crate::skipped::Skipped;
use crate::style::plural;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Array,
    Lines,
    Reviewdog,
    Rendered(Format),
}

impl Style {
    pub(crate) const fn is_ruff_json(self) -> bool {
        matches!(self, Self::Array | Self::Lines)
    }
}

const FLAG: &str = "--output-format";

pub(crate) fn style(args: &[OsString]) -> Option<Style> {
    let mut value = None;
    let mut iter = args.iter().filter_map(|arg| arg.to_str());
    while let Some(arg) = iter.next() {
        if arg == FLAG {
            value = iter.next();
        } else if let Some(given) = arg.strip_prefix("--output-format=") {
            value = Some(given);
        }
    }
    let from_env = std::env::var("RUFF_OUTPUT_FORMAT").ok();
    match value.or(from_env.as_deref())? {
        "json" => Some(Style::Array),
        "json-lines" => Some(Style::Lines),
        "rdjson" => Some(Style::Reviewdog),
        "sarif" => Some(Style::Rendered(Format::Sarif)),
        "github" => Some(Style::Rendered(Format::Github)),
        "gitlab" => Some(Style::Rendered(Format::Gitlab)),
        "junit" => Some(Style::Rendered(Format::Junit)),
        _ => None,
    }
}

pub(crate) const FMT_LETTERS: &str = "hlnqsuv";
pub(crate) const LINT_LETTERS: &str = "ehnqsvw";

pub(crate) fn apart(args: Vec<OsString>, known: &str) -> Vec<OsString> {
    let mut only_paths = false;
    args.into_iter()
        .flat_map(|arg| {
            only_paths |= arg == "--";
            let letters = arg
                .to_str()
                .and_then(|text| text.strip_prefix('-'))
                .filter(|letters| letters.len() > 1 && letters.chars().all(|c| known.contains(c)));
            match letters {
                Some(letters) if !only_paths => {
                    letters.chars().map(|c| format!("-{c}").into()).collect()
                }
                _ => vec![arg],
            }
        })
        .collect()
}

pub(crate) fn for_ruff(args: &[OsString]) -> Option<Vec<OsString>> {
    let style = style(args)?;
    let mut loud: Vec<OsString> = args
        .iter()
        .filter(|arg| {
            !["-q", "-s", "--quiet", "--silent"]
                .iter()
                .any(|quiet| arg == quiet)
        })
        .cloned()
        .collect();
    if !style.is_ruff_json() {
        return Some(as_json(&loud));
    }
    if loud.as_slice() == args {
        return None;
    }
    if !names_a_format(args) {
        let format = if style == Style::Lines {
            "json-lines"
        } else {
            "json"
        };
        loud.insert(0, format!("{FLAG}={format}").into());
    }
    Some(loud)
}

fn names_a_format(args: &[OsString]) -> bool {
    args.iter()
        .filter_map(|arg| arg.to_str())
        .any(|arg| arg.starts_with(FLAG))
}

fn as_json(args: &[OsString]) -> Vec<OsString> {
    let mut replaced: Vec<OsString> = Vec::with_capacity(args.len());
    for arg in args {
        let follows = replaced.last().is_some_and(|last| last == FLAG);
        replaced.push(match arg.to_str() {
            _ if follows => "json".into(),
            Some(text) if text.starts_with("--output-format=") => "--output-format=json".into(),
            _ => arg.clone(),
        });
    }
    if !names_a_format(&replaced) {
        replaced.insert(0, "--output-format=json".into());
    }
    replaced
}

fn place(message: &str) -> (usize, usize) {
    message
        .rsplit_once(" at ")
        .and_then(|(_, place)| place.split_once(':'))
        .and_then(|(row, column)| Some((row.parse().ok()?, column.parse().ok()?)))
        .unwrap_or((1, 1))
}

fn entry(root: &Path, path: &str, code: &str, message: &str) -> Value {
    let (row, column) = place(message);
    let start = json!({ "column": column, "row": row });
    json!({
        "cell": null,
        "code": code,
        "end_location": start,
        "filename": crate::slash::path(&dunce::simplified(root).join(path)),
        "fix": null,
        "location": start,
        "message": message,
        "name": code,
        "noqa_row": null,
        "severity": "error",
        "url": null,
    })
}

fn ruff_items(captured: Option<&Captured>) -> Vec<Value> {
    captured.map_or_else(Vec::new, |captured| {
        serde_json::Deserializer::from_str(&captured.stdout)
            .into_iter::<Value>()
            .map_while(Result::ok)
            .flat_map(|value| match value {
                Value::Array(found) => found,
                other => vec![other],
            })
            .collect()
    })
}

fn unformatted(kept: Option<&str>) -> String {
    kept.map_or_else(
        || "File would be reformatted".to_owned(),
        |reason| format!("File would be reformatted ({reason})"),
    )
}

fn entries(root: &Path, mut items: Vec<Value>, report: &Report) -> Vec<Value> {
    if report.failed.iter().any(|failed| failed.unread) {
        items.retain(|item| item["code"] != "io" || !item["filename"].is_null());
    }
    items.extend(
        report
            .changed
            .iter()
            .map(|file| entry(root, &file.path, "unformatted", &unformatted(file.kept))),
    );
    items.extend(
        report
            .failed
            .iter()
            .map(|file| entry(root, &file.path, "failed-to-format", file.reason())),
    );
    items.extend(crate::skipped::all_unread().iter().map(|(path, reason)| {
        let rel = crate::engine::relative(root, path);
        entry(root, &rel, "failed-to-format", reason)
    }));
    let base = dunce::simplified(root);
    items.sort_by_cached_key(|item| {
        let filename = Path::new(item["filename"].as_str().unwrap_or_default());
        let simple = dunce::simplified(filename);
        simple
            .strip_prefix(base)
            .unwrap_or(simple)
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    });
    items.dedup();
    items
}

fn number(item: &Value, place: &str) -> usize {
    item.pointer(place)
        .and_then(Value::as_u64)
        .and_then(|number| usize::try_from(number).ok())
        .unwrap_or(1)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn diagnostic(root: &Path, item: &Value) -> Diagnostic {
    let filename = text(&item["filename"]);
    let path = if filename.is_empty() {
        ".".to_owned()
    } else {
        crate::engine::relative(root, Path::new(&filename))
    };
    Diagnostic {
        rule: format!("fmt/{}", item["code"].as_str().unwrap_or("error")).into(),
        severity: Severity::Error,
        path: path.into(),
        line: number(item, "/location/row"),
        column: number(item, "/location/column"),
        end_line: number(item, "/end_location/row"),
        end_column: number(item, "/end_location/column"),
        message: text(&item["message"]).into(),
        source: None,
        fixable: false,
        unsafe_fix: false,
    }
}

fn reviewdog(items: &[Diagnostic]) -> Value {
    let found: Vec<Value> = items
        .iter()
        .map(|item| {
            json!({
                "code": { "value": item.rule },
                "location": {
                    "path": item.path,
                    "range": {
                        "start": { "line": item.line, "column": item.column },
                        "end": { "line": item.end_line, "column": item.end_column },
                    },
                },
                "message": item.message,
                "severity": "ERROR",
            })
        })
        .collect();
    json!({
        "source": { "name": "rasp", "url": "https://rasp.pulkit.page" },
        "severity": "ERROR",
        "diagnostics": found,
    })
}

fn is_failure(item: &Value) -> bool {
    item["code"] != "unformatted"
}

fn incomplete(items: &[Value], python: &Python<'_>) -> Option<ToolFailure> {
    let files: BTreeSet<&str> = items
        .iter()
        .filter(|item| is_failure(item))
        .map(|item| item["filename"].as_str().unwrap_or_default())
        .collect();
    let message = if !files.is_empty() {
        format!("{} could not be formatted", plural(files.len(), "file"))
    } else if python.failed() {
        "ruff could not check the Python files; its message is on stderr".to_owned()
    } else {
        return None;
    };
    Some(ToolFailure {
        tool: "fmt".to_owned(),
        problem: Problem::Failed,
        message,
    })
}

pub(crate) struct Python<'a> {
    pub(crate) captured: Option<&'a Captured>,
    pub(crate) files: usize,
    pub(crate) stopped: bool,
}

impl Python<'_> {
    fn failed(&self) -> bool {
        self.stopped || self.captured.is_some_and(|captured| captured.code >= 2)
    }

    fn checked(&self, items: &[Value]) -> usize {
        let failed: BTreeSet<&str> = items
            .iter()
            .filter(|item| item["code"] != "unformatted")
            .filter_map(|item| item["filename"].as_str())
            .collect();
        if self.failed() && failed.is_empty() {
            0
        } else {
            self.files.saturating_sub(failed.len())
        }
    }
}

pub(crate) fn write(root: &Path, python: &Python<'_>, report: &Report, style: Style) -> Result<u8> {
    let from_ruff = ruff_items(python.captured);
    let files = report.files.saturating_sub(report.failed.len()) + python.checked(&from_ruff);
    let mut items = entries(root, from_ruff, report);
    let failure = incomplete(&items, python);
    if let Some(failure) = &failure
        && !matches!(style, Style::Rendered(_))
        && !items.iter().any(is_failure)
    {
        items.push(entry(root, "", "failed-to-format", &failure.message));
    }
    for failed in &report.failed {
        let (gap, reason) = failed.after_the_path(": ");
        let line = format!("{}{gap}{reason}", failed.path);
        writeln!(
            rasp_write::stderr(),
            "error: {}",
            crate::style::visible_but_colored(&line)
        )?;
    }
    let mut out = rasp_write::stdout().lock();
    if style == Style::Array {
        let whole = by::nothing().map_or_else(
            || json!({ "diagnostics": items, "skipped": report.skipped }),
            |nothing| {
                json!({
                    "diagnostics": items,
                    "skipped": report.skipped,
                    "noFileChecked": nothing,
                })
            },
        );
        serde_json::to_writer_pretty(&mut out, &whole)?;
        writeln!(out)?;
    } else if style == Style::Lines {
        let skipped = report.skipped.iter().map(|file| json!({ "skipped": file }));
        let nothing = by::nothing().map(|nothing| json!({ "noFileChecked": nothing }));
        for item in items.into_iter().chain(skipped).chain(nothing) {
            serde_json::to_writer(&mut out, &item)?;
            writeln!(out)?;
        }
    } else {
        let diagnostics: Vec<Diagnostic> =
            items.iter().map(|item| diagnostic(root, item)).collect();
        let skipped: Vec<Skipped> = report
            .skipped
            .iter()
            .map(|file| Skipped {
                said: false,
                was_named: false,
                ..file.clone()
            })
            .collect();
        if let Style::Rendered(format) = style {
            let outcome = Outcome {
                files_checked: files,
                duration: report.duration,
                skipped,
                diagnostics,
                failed: failure.into_iter().collect(),
                ..Outcome::default()
            };
            output::render(&mut out, format, &outcome, &root.to_string_lossy())?;
        } else {
            serde_json::to_writer_pretty(&mut out, &reviewdog(&diagnostics))?;
            writeln!(out)?;
            output::tell_skipped(&skipped)?;
            output::tell_nothing()?;
        }
    }
    if !matches!(style, Style::Rendered(_)) {
        output::tell_left_out(&root.to_string_lossy())?;
    }
    Ok(if report.failed.is_empty() {
        u8::from(!report.changed.is_empty())
    } else {
        2
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{Style, as_json, style};
    use crate::output::Format;

    fn args(given: &[&str]) -> Vec<OsString> {
        given.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_last_output_format_wins_and_text_formats_stay_with_ruff() {
        let sarif = args(&["--output-format=json", ".", "--output-format", "sarif"]);
        assert_eq!(style(&sarif), Some(Style::Rendered(Format::Sarif)));
        assert_eq!(style(&as_json(&sarif)), Some(Style::Array));
        assert_eq!(style(&args(&["--output-format=concise"])), None);
        assert_eq!(style(&args(&["--output-format"])), None);
    }
}
