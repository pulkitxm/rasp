use std::fmt::{self, Write as _};

use oxc_diagnostics::{Error, Severity};

#[derive(Default)]
pub(super) struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    pub(super) fn of(source: &[u8]) -> Self {
        let breaks = source.iter().enumerate().filter(|&(at, &byte)| {
            byte == b'\n' || (byte == b'\r' && source.get(at + 1) != Some(&b'\n'))
        });
        Self { starts: breaks.map(|(at, _)| at + 1).collect() }
    }

    pub(super) fn position(
        &self,
        source: &[u8],
        offset: usize,
        length: usize,
    ) -> Option<(usize, usize)> {
        if offset > source.len() || (offset + length).saturating_sub(1) > source.len() {
            return None;
        }
        let inside_break = offset > 0
            && source.get(offset) == Some(&b'\n')
            && source.get(offset - 1) == Some(&b'\r');
        let offset = offset - usize::from(inside_break);
        let line = self.starts.partition_point(|&start| start <= offset);
        let start = line.checked_sub(1).and_then(|at| self.starts.get(at)).copied().unwrap_or(0);
        Some((line, offset - start))
    }
}

struct Escaped<'a>(&'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut rest = self.0;
        while let Some(at) =
            rest.bytes().position(|byte| byte < b' ' || byte == b'"' || byte == b'\\')
        {
            let (plain, special) = rest.split_at(at);
            f.write_str(plain)?;
            match special.as_bytes()[0] {
                b'"' => f.write_str("\\\"")?,
                b'\\' => f.write_str("\\\\")?,
                b'\r' => f.write_str("\\r")?,
                b'\n' => f.write_str("\\n")?,
                b'\t' => f.write_str("\\t")?,
                0x08 => f.write_str("\\b")?,
                0x0c => f.write_str("\\f")?,
                byte => write!(f, "\\u{byte:04x}")?,
            }
            rest = &special[1..];
        }
        f.write_str(rest)
    }
}

fn render(output: &mut String, error: &Error, source: &[u8], lines: &Lines) -> fmt::Result {
    write!(output, r#"{{"message": "{}","#, Escaped(&error.to_string()))?;
    if let Some(code) = error.code() {
        write!(output, r#""code": "{}","#, Escaped(&code))?;
    }
    let severity = match error.severity() {
        Some(Severity::Error) | None => "error",
        Some(Severity::Warning) => "warning",
        Some(Severity::Advice) => "advice",
    };
    write!(output, r#""severity": "{severity}","#)?;
    if let Some(url) = error.url() {
        write!(output, r#""url": "{}","#, Escaped(&url))?;
    }
    if let Some(help) = error.help() {
        write!(output, r#""help": "{}","#, Escaped(&help))?;
    }
    if let Some(note) = error.note() {
        write!(output, r#""note": "{}","#, Escaped(&note))?;
    }
    let code = error.source_code();
    if let Some(code) = code {
        write!(output, r#""filename": "{}","#, Escaped(code.name().unwrap_or_default()))?;
    }
    output.push_str(r#""labels": ["#);
    for (index, label) in error.labels().iter().enumerate() {
        output.push_str(if index > 0 { ",{" } else { "{" });
        if let Some(name) = label.label() {
            write!(output, r#""label": "{}","#, Escaped(name))?;
        }
        let span = label.span();
        let (offset, length) = (span.start as usize, span.size() as usize);
        write!(output, r#""span": {{"offset": {offset},"length": {length},"#)?;
        match code.and_then(|_| lines.position(source, offset, length)) {
            Some((line, column)) => {
                write!(output, r#""line": {},"column": {}"#, line + 1, column + 1)?;
            }
            None => output.push_str(r#""line": null,"column": null"#),
        }
        output.push_str("}}");
    }
    output.push_str("]}");
    Ok(())
}

pub(super) fn array(errors: &[Error]) -> String {
    let mut output = String::from("[");
    let mut lines = Lines::default();
    let mut indexed: &[u8] = &[];
    for (index, error) in errors.iter().enumerate() {
        if index > 0 {
            output.push_str(",\n");
        }
        let source = error.source_code().map_or(&[][..], |code| code.data());
        if !std::ptr::eq(source, indexed) {
            lines = Lines::of(source);
            indexed = source;
        }
        render(&mut output, error, source, &lines).unwrap();
    }
    output.push(']');
    output
}

#[cfg(test)]
mod test {
    use std::sync::Arc;

    use oxc_diagnostics::{Error, JSONReportHandler, NamedSource, OxcDiagnostic};
    use oxc_span::Span;

    fn assert_same(errors: &[Error]) {
        let expected: Vec<String> = errors
            .iter()
            .map(|error| {
                let mut one = String::new();
                JSONReportHandler::new().render_report(&mut one, error.as_ref()).unwrap();
                one
            })
            .collect();
        assert_eq!(super::array(errors), format!("[{}]", expected.join(",\n")));
    }

    #[test]
    fn every_position_is_the_one_oxc_reports() {
        let parts = ["a", "\n", "\r", "\r\n", "\u{e9}"];
        for number in 0..5_usize.pow(5) {
            let text: String = (0..5).map(|at| parts[number / 5_usize.pow(at) % 5]).collect();
            let size = u32::try_from(text.len()).unwrap();
            let source = Arc::new(NamedSource::new("a.js", text));
            let spans = (0..=size + 2)
                .flat_map(|start| (start..=size + 3).map(move |end| Span::new(start, end)));
            let errors: Vec<Error> = spans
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
}
