use std::ops::Range;

#[derive(Default)]
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    depth: usize,
    column: usize,
    floor: Option<usize>,
    in_plain: bool,
    starts_a_value: bool,
    found: Vec<Range<usize>>,
}

pub(crate) fn over_several_lines(text: &str, blocks: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut blocks = blocks.iter().peekable();
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: usize::from(text.starts_with('\u{feff}')) * 3,
        ..Reader::default()
    };
    reader.start_line();
    while reader.at < reader.bytes.len() {
        if let Some(block) = blocks.next_if(|block| block.start <= reader.at)
            && block.end > reader.at
        {
            reader.at = block.end;
            reader.in_plain = false;
            reader.start_line();
        } else {
            reader.step();
        }
    }
    reader.found
}

impl Reader<'_> {
    fn start_line(&mut self) {
        let rest = self.bytes.get(self.at..).unwrap_or(&[]);
        let indent = rest.iter().take_while(|byte| **byte == b' ').count();
        let is_blank = matches!(rest.get(indent), None | Some(b'\n' | b'\r'));
        let is_deeper = self.floor.is_none_or(|floor| indent > floor);
        if rest.starts_with(b"---") {
            self.at += 3;
            self.depth = 0;
            self.in_plain = false;
        } else if is_blank || self.in_plain && (self.depth > 0 || is_deeper) {
            return;
        }
        self.in_plain = false;
        self.column = indent;
        self.floor = None;
        self.starts_a_value = true;
    }

    fn step(&mut self) {
        let byte = self.bytes.get(self.at).copied().unwrap_or_default();
        let before = self.at.checked_sub(1).and_then(|last| self.bytes.get(last));
        let next = self.bytes.get(self.at + 1);
        let is_apart = next.is_none_or(u8::is_ascii_whitespace);
        self.at += 1;
        match byte {
            b'\n' => self.start_line(),
            b' ' | b'\t' | b'\r' => {}
            b'#' if before.is_none_or(u8::is_ascii_whitespace) => {
                self.at = until(self.bytes, self.at, |byte| byte == b'\n');
                self.in_plain = false;
            }
            b'\'' | b'"' if self.starts_a_value => {
                let start = self.at - 1;
                self.at = closing(self.bytes, self.at, byte).unwrap_or(self.bytes.len());
                let quote = self.bytes.get(start..self.at).unwrap_or(&[]);
                if quote.contains(&b'\n') {
                    self.found.push(start..self.at);
                }
                self.starts_a_value = false;
            }
            b'!' | b'&' if self.starts_a_value => {
                self.at = until(self.bytes, self.at, |byte| byte.is_ascii_whitespace());
            }
            b':' if is_apart || self.depth > 0 && matches!(before, Some(b'\'' | b'"')) => {
                self.starts_a_value = true;
                self.in_plain = false;
                self.floor = Some(self.column);
            }
            b'-' | b'?' if self.starts_a_value && is_apart && self.depth == 0 => {
                let blanks = self.bytes.get(self.at..).unwrap_or(&[]);
                self.floor = Some(self.column);
                self.column += 1 + blanks.iter().take_while(|byte| **byte == b' ').count();
            }
            b'[' | b'{' if self.starts_a_value => self.depth += 1,
            b']' | b'}' if self.depth > 0 => {
                self.depth -= 1;
                self.starts_a_value = false;
                self.in_plain = false;
            }
            b',' if self.depth > 0 => {
                self.starts_a_value = true;
                self.in_plain = false;
            }
            _ => {
                self.starts_a_value = false;
                self.in_plain = true;
            }
        }
    }
}

fn until(bytes: &[u8], from: usize, is_end: impl Fn(u8) -> bool) -> usize {
    let rest = bytes.get(from..).unwrap_or(&[]);
    from + rest
        .iter()
        .position(|byte| is_end(*byte))
        .unwrap_or(rest.len())
}

fn closing(bytes: &[u8], from: usize, mark: u8) -> Option<usize> {
    let mut at = from;
    loop {
        let byte = *bytes.get(at)?;
        let is_escaped = byte == b'\\' && mark == b'"'
            || byte == mark && mark == b'\'' && bytes.get(at + 1) == Some(&mark);
        if is_escaped {
            at += 2;
        } else if byte == mark {
            return Some(at + 1);
        } else {
            at += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::over_several_lines;

    fn found(text: &str) -> Vec<&str> {
        over_several_lines(text, &crate::rules::yaml_blocks(text))
            .into_iter()
            .filter_map(|quote| text.get(quote))
            .collect()
    }

    #[test]
    fn a_quote_is_found_where_a_value_starts() {
        for before in [
            "a: ",
            "a:   ",
            "- ",
            "- - ",
            "a: !!str ",
            "a: &x ",
            "",
            "--- ",
            "a: [b, ",
            "{a: ",
            "{\"a\":",
            "a:\n  ",
            "a: 'x' # it's\nb: ",
            "a: |\n  it's\nb: ",
            "? ",
            "\u{feff}",
            "a: foo\n  'bar\nb: ",
            "- foo\n  'bar\n- ",
            "- a: foo\n  'c': d\n  b: ",
            "a: [b\n  'c, d]\nb: ",
            "a: b # c\nd: ",
            "a: b\n\n  'c\nd: ",
            "- a: b\n    'c\n  d: ",
            "a:\n- b\n- ",
            "\"a # b\": | # c\n  it's\nb: ",
        ] {
            for quote in ["'b\n  # c'", "'it''s\n  # c'", "\"b\\\"\n  # c\""] {
                assert_eq!(
                    found(&format!("{before}{quote}\nz: 1\n")),
                    [quote],
                    "{before}"
                );
            }
        }
    }

    #[test]
    fn an_apostrophe_in_a_text_opens_nothing() {
        for text in [
            "a: 'x' # it's\n# b\nc: 1 # don't\n",
            "a: it's\n# b\nc: don't\n",
            "a: b, 'c\n# b\nd: 'e'\n",
            "a: |\n  'b\n  c\n# d\ne: |\n  'f\n",
            "a: \"b\"\n'c': 'd'\n",
            "",
        ] {
            assert_eq!(found(text), Vec::<&str>::new(), "{text}");
        }
    }
}
