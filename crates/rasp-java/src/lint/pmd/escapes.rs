use super::Violation;
use crate::lexer::ESCAPE_OUTSIDE_LITERAL;
use crate::token::SyntaxError;

struct Translated {
    text: String,
    marks: Vec<(usize, usize)>,
}

impl Translated {
    fn source_offset(&self, at: usize) -> usize {
        let after = self.marks.partition_point(|(text, _)| *text <= at);
        let mark = after.checked_sub(1).and_then(|last| self.marks.get(last));
        mark.map_or(at, |(text, source)| source + (at - text))
    }

    fn source_end(&self, end: usize) -> usize {
        let before = self.text.get(..end).unwrap_or_default();
        let Some(last) = before.chars().next_back() else {
            return self.source_offset(end);
        };
        let from = end - last.len_utf8();
        let start = self.source_offset(from);
        let is_escape = self.source_offset(end) - start != last.len_utf8();
        start
            + if is_escape {
                last.len_utf16()
            } else {
                last.len_utf8()
            }
    }
}

struct Escape {
    unit: u32,
    end: usize,
}

fn escape(source: &[u8], at: usize) -> Option<Escape> {
    let before = source.get(..at)?;
    let backslashes = before.iter().rev().take_while(|&&b| b == b'\\').count();
    if source.get(at..at + 2)? != b"\\u" || backslashes % 2 != 0 {
        return None;
    }
    let mut digits = at + 1;
    while source.get(digits) == Some(&b'u') {
        digits += 1;
    }
    let mut unit = 0;
    for byte in source.get(digits..digits + 4)? {
        unit = unit * 16 + char::from(*byte).to_digit(16)?;
    }
    Some(Escape {
        unit,
        end: digits + 4,
    })
}

fn scalar(source: &[u8], first: Escape) -> Option<(char, usize)> {
    if !(0xd800..0xdc00).contains(&first.unit) {
        return Some((char::from_u32(first.unit)?, first.end));
    }
    let second = escape(source, first.end)?;
    let low = second.unit.checked_sub(0xdc00).filter(|low| *low < 0x400)?;
    let code = 0x1_0000 + ((first.unit - 0xd800) << 10) + low;
    Some((char::from_u32(code)?, second.end))
}

fn translate(source: &str) -> Option<Translated> {
    let mut text = String::with_capacity(source.len());
    let mut marks = Vec::new();
    let mut copied = 0;
    let mut from = 0;
    while let Some(found) = source.get(from..).and_then(|rest| rest.find("\\u")) {
        let at = from + found;
        from = at + 2;
        let Some((c, end)) =
            escape(source.as_bytes(), at).and_then(|first| scalar(source.as_bytes(), first))
        else {
            continue;
        };
        text.push_str(source.get(copied..at)?);
        text.push(c);
        marks.push((text.len(), end));
        copied = end;
        from = end;
    }
    text.push_str(source.get(copied..)?);
    (!marks.is_empty()).then_some(Translated { text, marks })
}

struct Lines<'t> {
    text: &'t str,
    starts: Vec<usize>,
}

impl<'t> Lines<'t> {
    fn new(text: &'t str) -> Self {
        let bytes = text.as_bytes();
        let ends = bytes.iter().enumerate().filter(|(at, byte)| {
            **byte == b'\n' || (**byte == b'\r' && bytes.get(at + 1) != Some(&b'\n'))
        });
        let starts = std::iter::once(0).chain(ends.map(|(at, _)| at + 1));
        Self {
            text,
            starts: starts.collect(),
        }
    }

    fn start(&self, index: usize) -> usize {
        self.starts.get(index).copied().unwrap_or(self.text.len())
    }

    fn offset(&self, (line, column): (u32, u32)) -> usize {
        let start = self.start((line as usize).saturating_sub(1));
        let mut left = (column as usize).saturating_sub(1);
        let mut at = start;
        for c in self.text.get(start..).unwrap_or_default().chars() {
            if left == 0 {
                break;
            }
            left = left.saturating_sub(c.len_utf16());
            at += c.len_utf8();
        }
        at
    }

    fn place(&self, at: usize, is_end: bool) -> (u32, u32) {
        let mut line = self.starts.partition_point(|start| *start <= at) - 1;
        if is_end && line > 0 && self.start(line) == at {
            line -= 1;
        }
        let text = self.text.get(self.start(line)..at).unwrap_or_default();
        let units: usize = text.chars().map(char::len_utf16).sum();
        let units = units - usize::from(text.ends_with("\r\n"));
        let number = |value: usize| u32::try_from(value + 1).unwrap_or(u32::MAX);
        (number(line), number(units))
    }
}

pub(super) fn lint(
    source: &str,
    run: impl Fn(&str) -> Result<Vec<Violation>, SyntaxError>,
) -> Result<Vec<Violation>, SyntaxError> {
    let refused = match run(source) {
        Err(error) if error.message == ESCAPE_OUTSIDE_LITERAL => error,
        done => return done,
    };
    let Some(translated) = translate(source) else {
        return Err(refused);
    };
    let found = run(&translated.text).map_err(|error| SyntaxError {
        offset: u32::try_from(translated.source_offset(error.offset as usize)).unwrap_or(u32::MAX),
        ..error
    })?;
    let (from, to) = (Lines::new(&translated.text), Lines::new(source));
    let found = found.into_iter().map(|violation| {
        let start = translated.source_offset(from.offset(violation.start));
        let end = translated.source_end(from.offset(violation.end));
        Violation {
            start: to.place(start, false),
            end: to.place(end, true),
            ..violation
        }
    });
    Ok(found.collect())
}

#[cfg(test)]
mod tests {
    use super::translate;

    fn text(source: &str) -> Option<String> {
        translate(source).map(|translated| translated.text)
    }

    #[test]
    fn escapes_are_translated_as_javac_does() {
        for (source, want) in [
            ("int \\u0061b\\uuuu0063;", "int abc;"),
            ("a\\u000Ab", "a\nb"),
            ("\\uD801\\uDC00", "\u{10400}"),
            ("\"\\\\\\u0041\"", "\"\\\\A\""),
            ("\\u005cu0041", "\\u0041"),
        ] {
            assert_eq!(text(source).as_deref(), Some(want), "{source}");
        }
        for source in ["\"\\\\u0041\"", "\\uxyz", "\\uD801", "a"] {
            assert_eq!(text(source), None, "{source}");
        }
    }

    #[test]
    fn a_place_in_the_translated_text_is_found_in_the_source() {
        let translated = translate("a\\u0062c\\u0064e").unwrap();
        assert_eq!(translated.text, "abcde");
        let places: Vec<usize> = (0..=5).map(|at| translated.source_offset(at)).collect();
        assert_eq!(places, [0, 1, 7, 8, 14, 15]);
        let ends: Vec<usize> = (1..=5).map(|end| translated.source_end(end)).collect();
        assert_eq!(ends, [1, 2, 8, 9, 15]);
    }
}
