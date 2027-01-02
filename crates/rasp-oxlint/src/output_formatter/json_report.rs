use std::fmt::{self, Write as _};

use oxc_diagnostics::{Error, Severity};

#[derive(Default)]
pub(super) struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    pub(super) fn of(source: &[u8]) -> Self {
        let is_break = |at: &usize| source.get(*at..*at + 2) != Some(b"\r\n");
        let breaks = memchr::memchr2_iter(b'\n', b'\r', source).filter(is_break);
        Self { starts: breaks.map(|at| at + 1).collect() }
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
        while let Some((at, byte)) =
            rest.bytes().enumerate().find(|&(_, byte)| byte < b' ' || byte == b'"' || byte == b'\\')
        {
            let (plain, special) = rest.split_at(at);
            f.write_str(plain)?;
            match byte {
                b'"' => f.write_str("\\\"")?,
                b'\\' => f.write_str("\\\\")?,
                b'\r' => f.write_str("\\r")?,
                b'\n' => f.write_str("\\n")?,
                b'\t' => f.write_str("\\t")?,
                0x08 => f.write_str("\\b")?,
                0x0c => f.write_str("\\f")?,
                byte => write!(f, "\\u{byte:04x}")?,
            }
            rest = special.split_at(1).1;
        }
        f.write_str(rest)
    }
}

fn characters(source: &[u8], start: usize, offset: usize, length: usize) -> Option<(usize, usize)> {
    let before = source.get(start..offset)?;
    let inside = source.get(offset..offset + length)?;
    if before.is_ascii() && inside.is_ascii() {
        return None;
    }
    let count = |text| std::str::from_utf8(text).ok().map(|text| text.chars().count());
    Some((count(before)? + 1, count(inside)?))
}

fn render(
    output: &mut String,
    error: &Error,
    source: &[u8],
    lines: &Lines,
    counts_characters: bool,
) -> fmt::Result {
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
                if counts_characters
                    && let Some((column, length)) = offset
                        .checked_sub(column)
                        .and_then(|start| characters(source, start, offset, length))
                {
                    write!(output, r#","characters": {{"column": {column},"length": {length}}}"#)?;
                }
            }
            None => output.push_str(r#""line": null,"column": null"#),
        }
        output.push_str("}}");
    }
    output.push_str("]}");
    Ok(())
}

pub(super) fn array(errors: &[Error]) -> String {
    report(errors, false)
}

pub(super) fn array_with_characters(errors: &[Error]) -> String {
    report(errors, true)
}

fn report(errors: &[Error], counts_characters: bool) -> String {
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
        render(&mut output, error, source, &lines, counts_characters).unwrap();
    }
    output.push(']');
    output
}
