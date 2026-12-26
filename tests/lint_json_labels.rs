#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use oxc_diagnostics::{JSONReportHandler, LabeledSpan, NamedSource, OxcDiagnostic};
use oxc_span::Span;
use serde_json::Value;

#[expect(clippy::redundant_pub_crate, reason = "the module is a file of oxlint")]
mod json_report {
    include!("../crates/rasp-oxlint/src/output_formatter/json_report.rs");
}

const PIECES: [&str; 14] = [
    "a",
    "b",
    " ",
    "\t",
    "\r",
    "\n",
    "\r\n",
    "\"",
    "\\",
    "\u{e9}",
    "\u{65e5}",
    "\u{1f980}",
    "\u{2028}",
    "\u{feff}",
];

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound).unwrap()).unwrap()
    }

    fn text(&mut self) -> String {
        let length = self.below(40);
        (0..length)
            .map(|_| PIECES[self.below(PIECES.len())])
            .collect()
    }

    fn label(&mut self, source: &str) -> LabeledSpan {
        let offset = self.below(source.len() + 3);
        let room = (source.len() + 1).saturating_sub(offset);
        let length = match self.below(4) {
            0 => 0,
            1 => self.below(source.len() + 3),
            _ => self.below(room.min(6) + 1),
        };
        let span = span(offset, length);
        if self.below(2) == 0 {
            span.into()
        } else {
            span.label(self.text())
        }
    }
}

fn span(offset: usize, length: usize) -> Span {
    Span::sized(
        u32::try_from(offset).unwrap(),
        u32::try_from(length).unwrap(),
    )
}

fn report(error: &oxc_diagnostics::Error) -> String {
    let mut report = String::new();
    JSONReportHandler::new()
        .render_report(&mut report, error.as_ref())
        .unwrap();
    report
}

fn assert_like_the_handler(errors: &[oxc_diagnostics::Error], shown: &str) {
    let expected: Vec<_> = errors.iter().map(report).collect();
    assert_eq!(
        json_report::array(errors),
        format!("[{}]", expected.join(",\n")),
        "{shown}"
    );
}

#[test]
fn every_span_of_a_short_source_is_placed_like_the_report_handler() {
    let source = "a\r\nbc\n\n\rd\u{e9}\r\r\ne\tf\n";
    let ends = 0..=source.len() + 2;
    for start in ends.clone() {
        for end in start..=*ends.end() {
            let span = span(start, end - start);
            let error = OxcDiagnostic::warn("message")
                .with_labels([span.label("a \"b\"\u{1}\n"), Span::new(0, 1).into()])
                .with_source_code(NamedSource::new("file://test.ts", source));
            assert_like_the_handler(&[error], &format!("{start}..{end}"));
        }
    }
}

#[test]
fn many_reports_over_shared_sources_are_placed_like_the_report_handler() {
    const INPUTS: usize = 20_000;
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut checked = 0;
    for input in 0..INPUTS {
        let texts: Vec<_> = (0..=random.below(3)).map(|_| random.text()).collect();
        let sources: Vec<_> = texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                Arc::new(NamedSource::new(format!("file://{index}.ts"), text.clone()))
            })
            .collect();
        let errors: Vec<_> = (0..=random.below(8))
            .map(|_| {
                let file = random.below(sources.len());
                let labels: Vec<_> = (0..random.below(4))
                    .map(|_| random.label(&texts[file]))
                    .collect();
                OxcDiagnostic::warn("message")
                    .with_labels(labels)
                    .with_source_code(Arc::clone(&sources[file]))
            })
            .collect();
        checked += errors.len();
        assert_like_the_handler(&errors, &format!("input {input}: {texts:?}"));
    }
    assert!(checked > INPUTS);
}

const FILES: [(&str, &str); 7] = [
    ("lf.js", "// \u{e9}\ndebugger;\n\tdebugger; debugger;\n"),
    (
        "crlf.js",
        "// \u{65e5}\u{1f980}\r\ndebugger;\r\n\r\n\tif (a) debugger;\r\n",
    ),
    ("cr.js", "// \u{e9}\rdebugger;\r\rif (b) { debugger; }\r"),
    (
        "mixed.js",
        "debugger;\r\r\ndebugger;\n\rdebugger;\u{2028}debugger;\r",
    ),
    ("bom.js", "\u{feff}debugger;\n/* \u{e9} */ debugger;\n"),
    ("end.js", "/* \u{1f980}\u{e9} */\ndebugger"),
    ("alone.ts", "debugger"),
];

fn lint(root: &Path) -> Vec<Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "json"])
        .env("RASP_NO_CACHE", "1")
        .current_dir(root)
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {output:?}"));
    report["diagnostics"].as_array().unwrap().clone()
}

fn place(value: &Value) -> usize {
    usize::try_from(value.as_u64().unwrap()).unwrap()
}

fn by_the_handler(name: &'static str, text: &str) -> Vec<(usize, usize)> {
    text.match_indices("debugger")
        .map(|(offset, found)| {
            let error = OxcDiagnostic::warn("message")
                .with_label(span(offset, found.len()))
                .with_source_code(NamedSource::new(name, text.to_owned()));
            let report: Value = serde_json::from_str(&report(&error)).unwrap();
            let shown = &report["labels"][0]["span"];
            (place(&shown["line"]), place(&shown["column"]))
        })
        .collect()
}

#[test]
fn rasp_lint_places_labels_like_the_report_handler() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in FILES {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let diagnostics = lint(dir.path());
    for (name, text) in FILES {
        let mut shown: Vec<_> = diagnostics
            .iter()
            .filter(|diagnostic| {
                diagnostic["rule"] == "oxlint/eslint/no-debugger" && diagnostic["path"] == name
            })
            .map(|diagnostic| (place(&diagnostic["line"]), place(&diagnostic["column"])))
            .collect();
        shown.sort_unstable();
        assert_eq!(
            shown,
            by_the_handler(name, text),
            "{name}: {diagnostics:#?}"
        );
    }
}
