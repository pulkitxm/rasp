use std::collections::BTreeMap;
use std::io::Write;

use anyhow::Result;
use serde::{Serialize, Serializer};
use serde_json::{Value, json};

use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{Outcome, ToolFailure};
use crate::output::{Format, xml_escape};
use crate::style::visible;

const SHARED: [&str; 5] = ["github", "gitlab", "json", "junit", "sarif"];
const OF_RUFF: [&str; 7] = [
    "azure",
    "concise",
    "full",
    "grouped",
    "json-lines",
    "pylint",
    "rdjson",
];
const OF_OXLINT: [&str; 5] = ["agent", "checkstyle", "default", "stylish", "unix"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Engine {
    Ruff,
    Oxlint,
}

impl Engine {
    const fn name(self) -> &'static str {
        match self {
            Self::Ruff => "ruff",
            Self::Oxlint => "oxlint",
        }
    }

    const fn own(self) -> &'static [&'static str] {
        match self {
            Self::Ruff => &OF_RUFF,
            Self::Oxlint => &OF_OXLINT,
        }
    }
}

fn listed(names: impl IntoIterator<Item = &'static str>) -> String {
    let mut names: Vec<&str> = names.into_iter().collect();
    names.sort_unstable();
    names.join(", ")
}

pub(crate) fn why_unknown(name: &str) -> Option<String> {
    let known = [&SHARED[..], &OF_RUFF, &OF_OXLINT].concat();
    (!known.contains(&name)).then(|| {
        format!(
            "`{name}` is not an output format of rasp lint; use one of {}",
            listed(known)
        )
    })
}

pub(crate) fn only_of(name: &str) -> Option<Engine> {
    match name {
        "azure" | "json-lines" | "rdjson" => Some(Engine::Ruff),
        "agent" | "checkstyle" => Some(Engine::Oxlint),
        _ => None,
    }
}

pub(crate) fn is_of_oxlint(name: &str) -> bool {
    OF_OXLINT.contains(&name)
}

pub(crate) fn why_unprinted(name: &str, by: Engine) -> Option<String> {
    let owner = only_of(name).filter(|owner| *owner != by && name != "json-lines")?;
    Some(format!(
        "the format `{name}` of {} is for findings, and these options make {} print something else; use one of {}",
        owner.name(),
        by.name(),
        listed(SHARED.iter().chain(by.own()).copied())
    ))
}

pub(crate) fn as_rasp(name: &str) -> Option<Format> {
    Some(match name {
        "json" => Format::Json,
        "json-lines" => Format::JsonLines,
        "github" => Format::Github,
        "sarif" => Format::Sarif,
        "junit" => Format::Junit,
        "gitlab" => Format::Gitlab,
        "concise" | "unix" | "pylint" => Format::Compact,
        "rdjson" => Format::Rdjson,
        "azure" => Format::Azure,
        "agent" => Format::Agent,
        "checkstyle" => Format::Checkstyle,
        "full" | "grouped" | "default" | "stylish" => Format::Pretty,
        _ => return None,
    })
}

const fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warn | Severity::Off => "warning",
    }
}

fn incomplete(failure: &ToolFailure) -> String {
    format!("{} incomplete", failure.tool)
}

pub(crate) fn json_lines(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    for found in &outcome.diagnostics {
        serde_json::to_writer(&mut *out, found)?;
        writeln!(out)?;
    }
    for failure in &outcome.failed {
        serde_json::to_writer(&mut *out, &json!({ "failed": failure }))?;
        writeln!(out)?;
    }
    Ok(())
}

fn rdjson_finding(found: &Diagnostic) -> Value {
    json!({
        "message": found.message,
        "location": {
            "path": found.path,
            "range": {
                "start": { "line": found.line, "column": found.column },
                "end": { "line": found.end_line, "column": found.end_column },
            },
        },
        "severity": level(found.severity).to_uppercase(),
        "code": { "value": found.rule },
    })
}

fn rdjson_failure(failure: &ToolFailure) -> Value {
    json!({
        "message": failure.message,
        "location": { "path": "." },
        "severity": "ERROR",
        "code": { "value": incomplete(failure) },
    })
}

#[derive(Serialize)]
struct Rdjson<'a> {
    source: Value,
    severity: &'a str,
    diagnostics: RdjsonItems<'a>,
}

struct RdjsonItems<'a>(&'a Outcome);

impl Serialize for RdjsonItems<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let found = self.0.diagnostics.iter().map(rdjson_finding);
        serializer.collect_seq(found.chain(self.0.failed.iter().map(rdjson_failure)))
    }
}

pub(crate) fn rdjson(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    let report = Rdjson {
        source: json!({ "name": "rasp", "url": "https://rasp.pulkit.page" }),
        severity: "WARNING",
        diagnostics: RdjsonItems(outcome),
    };
    serde_json::to_writer_pretty(&mut *out, &report)?;
    writeln!(out)?;
    Ok(())
}

fn azure_data(text: &str) -> String {
    let text = text.replace('%', "%AZP25").replace('\r', "%0D");
    visible(&text.replace('\n', "%0A")).into_owned()
}

fn azure_property(text: &str) -> String {
    azure_data(text).replace(';', "%3B").replace(']', "%5D")
}

pub(crate) fn azure(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    for found in &outcome.diagnostics {
        writeln!(
            out,
            "##vso[task.logissue type={};sourcepath={};linenumber={};columnnumber={};code={};]{}",
            level(found.severity),
            azure_property(&found.path),
            found.line,
            found.column,
            azure_property(&found.rule),
            azure_data(&found.message)
        )?;
    }
    for failure in &outcome.failed {
        writeln!(
            out,
            "##vso[task.logissue type=error;code={};]{}",
            azure_property(&incomplete(failure)),
            azure_data(&failure.message)
        )?;
    }
    Ok(())
}

fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    visible(&words.join(" ")).into_owned()
}

pub(crate) fn agent(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    for found in &outcome.diagnostics {
        writeln!(
            out,
            "{}:{}:{}: {} {}: {}",
            visible(&found.path),
            found.line,
            found.column,
            level(found.severity),
            visible(&found.rule),
            one_line(&found.message)
        )?;
    }
    for failure in &outcome.failed {
        let (what, why) = (incomplete(failure), one_line(&failure.message));
        writeln!(out, "error {what}: {why}")?;
    }
    Ok(())
}

pub(crate) fn checkstyle(out: &mut dyn Write, outcome: &Outcome) -> Result<()> {
    let mut by_file: BTreeMap<&str, Vec<&Diagnostic>> = BTreeMap::new();
    for found in &outcome.diagnostics {
        by_file.entry(&found.path).or_default().push(found);
    }
    writeln!(out, "<?xml version=\"1.0\" encoding=\"utf-8\"?>")?;
    writeln!(out, "<checkstyle version=\"4.3\">")?;
    for (path, found) in by_file {
        writeln!(out, "<file name=\"{}\">", attribute(path))?;
        for found in found {
            writeln!(
                out,
                "<error line=\"{}\" column=\"{}\" severity=\"{}\" message=\"{}\" source=\"{}\" />",
                found.line,
                found.column,
                level(found.severity),
                attribute(&found.message),
                attribute(&found.rule)
            )?;
        }
        writeln!(out, "</file>")?;
    }
    if !outcome.failed.is_empty() {
        writeln!(out, "<file name=\".\">")?;
        for failure in &outcome.failed {
            writeln!(
                out,
                "<error severity=\"error\" message=\"{}\" source=\"{}\" />",
                attribute(&failure.message),
                attribute(&incomplete(failure))
            )?;
        }
        writeln!(out, "</file>")?;
    }
    writeln!(out, "</checkstyle>")?;
    Ok(())
}

fn attribute(text: &str) -> String {
    xml_escape(text)
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
        .replace('\t', "&#9;")
}
