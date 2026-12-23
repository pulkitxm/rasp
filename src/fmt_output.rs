use std::ffi::OsString;
use std::io::Write as _;
use std::path::Path;

use anyhow::Result;
use serde_json::{Value, json};

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Outcome;
use crate::fmt::Report;
use crate::output::{self, Format};
use crate::ruff_capture::Captured;
use crate::skipped::Skipped;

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
    match value? {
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

pub(crate) fn as_json(args: &[OsString]) -> Vec<OsString> {
    let mut replaced: Vec<OsString> = Vec::with_capacity(args.len());
    for arg in args {
        let follows = replaced.last().is_some_and(|last| last == FLAG);
        replaced.push(match arg.to_str() {
            _ if follows => "json".into(),
            Some(text) if text.starts_with("--output-format=") => "--output-format=json".into(),
            _ => arg.clone(),
        });
    }
    replaced
}

fn entry(root: &Path, path: &str, code: &str, message: &str) -> Value {
    let start = json!({ "column": 1, "row": 1 });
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

fn entries(root: &Path, captured: Option<&Captured>, report: &Report) -> Vec<Value> {
    let mut items: Vec<Value> = captured.map_or_else(Vec::new, |captured| {
        serde_json::Deserializer::from_str(&captured.stdout)
            .into_iter::<Value>()
            .map_while(Result::ok)
            .flat_map(|value| match value {
                Value::Array(found) => found,
                other => vec![other],
            })
            .collect()
    });
    if report.failed.iter().any(|failed| failed.unread) {
        items.retain(|item| item["code"] != "io" || !item["filename"].is_null());
    }
    items.extend(
        report
            .changed
            .iter()
            .map(|file| entry(root, &file.path, "unformatted", "File would be reformatted")),
    );
    for file in &report.skipped {
        let mut item = entry(root, &file.path, "skipped", &file.reason);
        if let Some(item) = item.as_object_mut() {
            drop(item.insert("severity".to_owned(), "warning".into()));
        }
        items.push(item);
    }
    items.extend(
        report
            .failed
            .iter()
            .map(|file| entry(root, &file.path, "failed-to-format", &file.message)),
    );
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
        rule: format!("fmt/{}", item["code"].as_str().unwrap_or("error")),
        severity: Severity::Error,
        path,
        line: number(item, "/location/row"),
        column: number(item, "/location/column"),
        end_line: number(item, "/end_location/row"),
        end_column: number(item, "/end_location/column"),
        message: text(&item["message"]),
        source: None,
        fixable: item["code"] == "unformatted",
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

pub(crate) fn write(
    root: &Path,
    captured: Option<&Captured>,
    report: &Report,
    files: usize,
    style: Style,
) -> Result<u8> {
    let items = entries(root, captured, report);
    for failed in &report.failed {
        writeln!(
            std::io::stderr(),
            "error: {}: {}",
            failed.path,
            failed.message
        )?;
    }
    let mut out = std::io::stdout().lock();
    if style == Style::Array {
        serde_json::to_writer_pretty(&mut out, &items)?;
        writeln!(out)?;
    } else if style == Style::Lines {
        for item in &items {
            serde_json::to_writer(&mut out, item)?;
            writeln!(out)?;
        }
    } else {
        let diagnostics: Vec<Diagnostic> = items
            .iter()
            .filter(|item| item["code"] != "skipped")
            .map(|item| diagnostic(root, item))
            .collect();
        let skipped: Vec<Skipped> = report
            .skipped
            .iter()
            .map(|file| Skipped::new(&file.path, file.reason.clone()))
            .collect();
        if let Style::Rendered(format) = style {
            let outcome = Outcome {
                files_checked: files,
                duration: report.duration,
                skipped,
                diagnostics,
                ..Outcome::default()
            };
            output::render(&mut out, format, &outcome, &root.to_string_lossy())?;
        } else {
            serde_json::to_writer_pretty(&mut out, &reviewdog(&diagnostics))?;
            writeln!(out)?;
            output::tell_skipped(&skipped)?;
        }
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
