use std::{
    borrow::Cow,
    cell::RefCell,
    fmt::{self, Write},
    rc::Rc,
};

use oxc_str::CompactStr;

use rustc_hash::FxHashSet;
use serde::Serialize;

use oxc_diagnostics::{
    Diagnostic, Error, JSONReportHandler, LabeledSpan, Severity, SourceCode,
    reporter::{DiagnosticReporter, DiagnosticResult},
};
use oxc_linter::{RuleCategory, rules::RULES};

use crate::output_formatter::InternalFormatter;

#[derive(Debug, Default)]
pub struct JsonOutputFormatter {
    reporter: JsonReporterWrapper,
}

impl InternalFormatter for JsonOutputFormatter {
    fn all_rules(&self, _enabled_rules: FxHashSet<(&str, &str)>) -> Option<String> {
        #[derive(Debug, Serialize)]
        struct RuleInfoJson<'a> {
            scope: &'a str,
            value: &'a str,
            category: RuleCategory,
            #[cfg(feature = "ruledocs")]
            version: &'a str,
            type_aware: bool,
            fix: String,
            default: bool,
            recommended: bool,
            docs_url: CompactStr,
        }

        // Determine which rules are turned on by default (same logic as RuleTable)
        let default_plugin_names = ["eslint", "unicorn", "typescript", "oxc"];
        let default_rules: FxHashSet<(&'static str, &'static str)> = RULES
            .iter()
            .filter(|rule| {
                rule.category() == RuleCategory::Correctness
                    && default_plugin_names.contains(&rule.plugin_name())
            })
            .map(|rule| (rule.plugin_name(), rule.name()))
            .collect();

        let mut rules_info: Vec<_> = RULES
            .iter()
            .map(|rule| RuleInfoJson {
                scope: rule.plugin_name(),
                value: rule.name(),
                category: rule.category(),
                #[cfg(feature = "ruledocs")]
                version: rule.version(),
                type_aware: rule.is_tsgolint_rule(),
                fix: rule.fix().to_string(),
                default: default_rules.contains(&(rule.plugin_name(), rule.name())),
                recommended: rule.is_recommended(),
                docs_url: format!(
                    "https://oxc.rs/docs/guide/usage/linter/rules/{}/{}.html",
                    rule.plugin_name(),
                    rule.name()
                )
                .into(),
            })
            .collect();

        rules_info.sort_unstable_by_key(|rule| (rule.scope, rule.value));

        Some(serde_json::to_string_pretty(&rules_info).expect("Failed to serialize"))
    }

    fn lint_command_info(&self, lint_command_info: &super::LintCommandInfo) -> Option<String> {
        let diagnostics = self.reporter.0.borrow_mut().render();
        let number_of_rules =
            lint_command_info.number_of_rules.map_or("null".to_string(), |x| x.to_string());
        let start_time = lint_command_info.start_time.as_secs_f64();

        Some(format!(
            r#"{{ "diagnostics": {},
              "number_of_files": {},
              "number_of_rules": {},
              "threads_count": {},
              "start_time": {}
            }}
            "#,
            diagnostics,
            lint_command_info.number_of_files,
            number_of_rules,
            lint_command_info.threads_count,
            start_time,
        ))
    }

    fn get_diagnostic_reporter(&self) -> Box<dyn DiagnosticReporter> {
        Box::new(self.reporter.clone())
    }
}

/// Renders reports as a JSON array of objects.
///
/// Note that, due to syntactic restrictions of JSON arrays, this reporter waits until all
/// diagnostics have been reported before writing them to the output stream.
#[derive(Default, Debug)]
struct JsonReporter {
    diagnostics: Vec<Error>,
}

#[derive(Clone, Debug, Default)]
pub struct JsonReporterWrapper(Rc<RefCell<JsonReporter>>);

impl DiagnosticReporter for JsonReporterWrapper {
    fn finish(&mut self, _result: &DiagnosticResult) -> Option<String> {
        None
    }

    fn render_error(&mut self, error: Error) -> Option<String> {
        self.0.borrow_mut().render_error(error)
    }
}

impl DiagnosticReporter for JsonReporter {
    fn finish(&mut self, _: &DiagnosticResult) -> Option<String> {
        None
    }

    fn render_error(&mut self, error: Error) -> Option<String> {
        self.diagnostics.push(error);
        None
    }
}

impl JsonReporter {
    pub(super) fn render(&mut self) -> String {
        format_json(&mut self.diagnostics)
    }
}

/// <https://github.com/fregante/eslint-formatters/tree/ae1fd9748596447d1fd09625c33d9e7ba9a3d06d/packages/eslint-formatter-json>
#[expect(
    clippy::missing_panics_doc,
    reason = "the handler writes into a String, which cannot fail"
)]
pub fn format_json(diagnostics: &mut Vec<Error>) -> String {
    let handler = JSONReportHandler::new();
    let mut output = String::from("[");
    // `lines` knows a source by its address, so every source lives until the end.
    let mut lines = LineStarts::default();
    for (index, error) in diagnostics.iter().enumerate() {
        if index > 0 {
            output.push_str(",\n");
        }
        match lines.locate_labels(error.as_ref()) {
            Some(locations) => {
                handler.render_report(&mut output, &WithoutLabels(error.as_ref())).unwrap();
                write_labels(&mut output, error.labels(), &locations);
            }
            None => handler.render_report(&mut output, error.as_ref()).unwrap(),
        }
    }
    diagnostics.clear();
    output.push(']');
    output
}

/// The starts of the lines of the source of the last diagnostic, as far as a label needed them.
///
/// [`JSONReportHandler`] looks for the line of a label from the start of the
/// source, once for each diagnostic. That takes time that grows with the square
/// of a file full of diagnostics.
#[derive(Default)]
struct LineStarts {
    source: Option<(*const u8, usize)>,
    starts: Vec<usize>,
    searched: usize,
}

impl LineStarts {
    /// The zero based line and column of each label. `None` leaves labels that
    /// are empty, out of bounds or inside a line break to [`JSONReportHandler`].
    fn locate_labels(&mut self, error: &dyn Diagnostic) -> Option<Vec<(usize, usize)>> {
        let data = error.source_code()?.data();
        let is_plain = |label: &LabeledSpan| {
            let start = label.offset() as usize;
            !label.is_empty()
                && start + label.len() as usize <= data.len()
                && !(data[start] == b'\n' && start > 0 && data[start - 1] == b'\r')
        };
        if !error.labels().iter().all(is_plain) {
            return None;
        }

        let source = Some((data.as_ptr(), data.len()));
        if self.source != source {
            self.source = source;
            self.starts.clear();
            self.starts.push(0);
            self.searched = 0;
        }
        let end = error.labels().iter().map(|label| label.offset() as usize).max().unwrap_or(0);
        if self.searched < end {
            let breaks = memchr::memchr2_iter(b'\n', b'\r', &data[self.searched..end]);
            self.starts.extend(breaks.map(|index| self.searched + index).filter_map(|index| {
                (data[index] == b'\n' || data.get(index + 1) != Some(&b'\n')).then_some(index + 1)
            }));
            self.searched = end;
        }
        let locate = |label: &LabeledSpan| {
            let offset = label.offset() as usize;
            let line = self.starts.partition_point(|start| *start <= offset) - 1;
            (line, offset - self.starts[line])
        };
        Some(error.labels().iter().map(locate).collect())
    }
}

/// Write the labels into the empty list that ends a report.
fn write_labels(output: &mut String, labels: &[LabeledSpan], locations: &[(usize, usize)]) {
    output.truncate(output.len() - "]}".len());
    for (index, (label, (line, column))) in labels.iter().zip(locations).enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push('{');
        if let Some(name) = label.label() {
            write!(output, r#""label": {},"#, serde_json::Value::from(name)).unwrap();
        }
        write!(
            output,
            r#""span": {{"offset": {},"length": {},"line": {},"column": {}}}}}"#,
            label.offset(),
            label.len(),
            line + 1,
            column + 1
        )
        .unwrap();
    }
    output.push_str("]}");
}

/// A diagnostic that hides its labels.
#[derive(Debug)]
struct WithoutLabels<'a>(&'a dyn Diagnostic);

impl fmt::Display for WithoutLabels<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0, f)
    }
}

impl std::error::Error for WithoutLabels<'_> {}

impl Diagnostic for WithoutLabels<'_> {
    fn code(&self) -> Option<Cow<'_, str>> {
        self.0.code()
    }

    fn severity(&self) -> Option<Severity> {
        self.0.severity()
    }

    fn help(&self) -> Option<Cow<'_, str>> {
        self.0.help()
    }

    fn note(&self) -> Option<Cow<'_, str>> {
        self.0.note()
    }

    fn url(&self) -> Option<Cow<'_, str>> {
        self.0.url()
    }

    fn source_code(&self) -> Option<&dyn SourceCode> {
        self.0.source_code()
    }
}

#[cfg(test)]
mod test {
    use std::time::Duration;

    use oxc_diagnostics::{NamedSource, OxcDiagnostic, reporter::DiagnosticResult};
    use oxc_span::Span;

    use crate::output_formatter::{
        InternalFormatter, LintCommandInfo, OxlintSuppressionFileAction, json::JsonOutputFormatter,
    };

    #[test]
    fn reporter() {
        let formatter = JsonOutputFormatter::default();

        let error = OxcDiagnostic::warn("error message")
            .with_label(Span::new(0, 8))
            .with_source_code(NamedSource::new("file://test.ts", "debugger;"));

        let mut diagnostic_reporter = formatter.get_diagnostic_reporter();
        let first_result = diagnostic_reporter.render_error(error);

        // reporter keeps it in memory
        assert!(first_result.is_none());

        // report not gives us all diagnostics at ones
        let second_result = diagnostic_reporter.finish(&DiagnosticResult::default());

        assert!(second_result.is_none());
        let output = formatter
            .lint_command_info(&LintCommandInfo {
                number_of_files: 0,
                number_of_rules: Some(0),
                start_time: Duration::new(0, 0),
                threads_count: 1,
                oxlint_suppression_file_action: OxlintSuppressionFileAction::None,
                rule_timings: None,
            })
            .unwrap();
        assert_eq!(
            &output,
            "{ \"diagnostics\": [{\"message\": \"error message\",\"severity\": \"warning\",\"filename\": \"file://test.ts\",\"labels\": [{\"span\": {\"offset\": 0,\"length\": 8,\"line\": 1,\"column\": 1}}]}],\n              \"number_of_files\": 0,\n              \"number_of_rules\": 0,\n              \"threads_count\": 1,\n              \"start_time\": 0\n            }\n            "
        );
    }

    /// The lines and columns found here are those of the report handler.
    #[test]
    fn labels_match_the_report_handler() {
        let source = "a\r\nbc\n\n\rd\u{e9}\r\r\ne\tf\n";
        let ends = (0..=source.len() + 2).collect::<Vec<_>>();
        for &start in &ends {
            for &end in ends.iter().filter(|end| **end >= start) {
                let span = Span::new(u32::try_from(start).unwrap(), u32::try_from(end).unwrap());
                let error = OxcDiagnostic::warn("message")
                    .with_labels([span.label("a \"b\"\u{1}\n"), Span::new(0, 1).into()])
                    .with_source_code(NamedSource::new("file://test.ts", source));
                let mut expected = String::new();
                oxc_diagnostics::JSONReportHandler::new()
                    .render_report(&mut expected, error.as_ref())
                    .unwrap();
                assert_eq!(super::format_json(&mut vec![error]), format!("[{expected}]"));
            }
        }
    }
}
