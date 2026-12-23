use std::ops::Range;

pub(crate) fn over_several_lines(text: &str, blocks: &[Range<usize>]) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut blocks = blocks.iter().peekable();
    let mut found = Vec::new();
    let mut at = 0;
    let mut depth = 0_usize;
    let mut starts_a_value = true;
    while let Some(&byte) = bytes.get(at) {
        if let Some(block) = blocks.next_if(|block| block.start <= at) {
            starts_a_value = true;
            if block.end > at {
                at = block.end;
                continue;
            }
        }
        let before = at.checked_sub(1).and_then(|last| bytes.get(last));
        let starts_a_line = before.is_none_or(|last| *last == b'\n');
        let is_apart = bytes.get(at + 1).is_none_or(u8::is_ascii_whitespace);
        match byte {
            b'\n' => starts_a_value = true,
            b' ' | b'\t' | b'\r' => {}
            b'#' if before.is_none_or(u8::is_ascii_whitespace) => {
                at = until(bytes, at, |byte| byte == b'\n');
                continue;
            }
            b'-' if starts_a_line
                && bytes.get(at..).is_some_and(|rest| rest.starts_with(b"---")) =>
            {
                at += 3;
                depth = 0;
                continue;
            }
            b'\'' | b'"' if starts_a_value => {
                let end = closing(bytes, at + 1, byte).unwrap_or(bytes.len());
                if bytes
                    .get(at..end)
                    .is_some_and(|quote| quote.contains(&b'\n'))
                {
                    found.push(at..end);
                }
                starts_a_value = false;
                at = end;
                continue;
            }
            b'!' | b'&' if starts_a_value => {
                at = until(bytes, at, |byte| byte.is_ascii_whitespace());
                continue;
            }
            b':' => starts_a_value = is_apart || matches!(before, Some(b'\'' | b'"')),
            b'-' | b'?' => starts_a_value = starts_a_value && is_apart,
            b'[' | b'{' if starts_a_value => depth += 1,
            b']' | b'}' => {
                depth = depth.saturating_sub(1);
                starts_a_value = false;
            }
            b',' => starts_a_value = depth > 0,
            _ => starts_a_value = false,
        }
        at += 1;
    }
    found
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
