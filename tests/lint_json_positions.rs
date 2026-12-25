#![cfg(feature = "js")]

use std::sync::Arc;

use oxc_diagnostics::{Error, JSONReportHandler, NamedSource, OxcDiagnostic};
use oxc_span::Span;

mod json_report {
    include!("../crates/rasp-oxlint/src/output_formatter/json_report.rs");
}

fn assert_same(errors: &[Error]) {
    let expected: Vec<String> = errors
        .iter()
        .map(|error| {
            let mut one = String::new();
            JSONReportHandler::new()
                .render_report(&mut one, error.as_ref())
                .unwrap();
            one
        })
        .collect();
    assert_eq!(
        json_report::array(errors),
        format!("[{}]", expected.join(",\n"))
    );
}

#[test]
fn every_position_is_the_one_oxc_reports() {
    let parts = ["a", "\n", "\r", "\r\n", "\u{e9}"];
    for number in 0..5_usize.pow(5) {
        let mut rest = number;
        let text: String = std::iter::repeat_with(|| {
            let part = parts[rest % 5];
            rest = rest.div_euclid(5);
            part
        })
        .take(5)
        .collect();
        let size = u32::try_from(text.len()).unwrap();
        let source = Arc::new(NamedSource::new("a.js", text));
        let errors: Vec<Error> = (0..=size + 2)
            .flat_map(|start| (start..=size + 3).map(move |end| Span::new(start, end)))
            .map(|span| {
                OxcDiagnostic::warn("found")
                    .with_label(span)
                    .and_label(Span::new(0, 0).label("other"))
                    .with_source_code(Arc::clone(&source))
            })
            .collect();
        assert_same(&errors);
    }
}

#[test]
fn every_text_is_written_as_oxc_writes_it() {
    let text: String = (0..0x250).filter_map(char::from_u32).collect();
    let shown = || {
        OxcDiagnostic::error(text.clone())
            .with_error_code("eslint", "no-debugger")
            .with_help(text.clone())
            .with_note(text.clone())
            .with_url("https://a.b/\"c\"")
            .with_label(Span::new(1, 2).label(text.clone()))
    };
    assert_same(&[]);
    assert_same(&[
        shown().into(),
        shown().with_source_code(NamedSource::new(text.clone(), text.clone())),
        OxcDiagnostic::warn("").into(),
        OxcDiagnostic::warn("\0").with_source_code(NamedSource::new("", "")),
    ]);
}
