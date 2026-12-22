const BACKSLASH_ESCAPES: u8 = 1;
const HASH_COMMENTS: u8 = 2;
const SLASH_COMMENTS: u8 = 4;
const BRACKET_NAMES: u8 = 8;
const READINGS: std::ops::Range<u8> = 0..16;

const FREE_TEXT: [&str; 4] = ["prompt", "rem", "remark", "\\"];

pub(super) fn never_closed(text: &str) -> bool {
    !holds_free_text(text)
        && READINGS
            .into_iter()
            .all(|reading| is_open(text.as_bytes(), reading))
}

fn holds_free_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("q'")
        || lower.lines().any(|line| {
            let line = line.trim_start();
            let word = line.split_whitespace().next().unwrap_or_default();
            FREE_TEXT.contains(&word)
                || line.starts_with('\\')
                || (word == "copy" && line.contains("stdin"))
        })
        || lower.contains("from stdin")
}

fn is_open(text: &[u8], reading: u8) -> bool {
    let with = |convention: u8| reading & convention != 0;
    let mut depth = 0_usize;
    let mut at = 0;
    while let Some(byte) = text.get(at) {
        let rest = text.get(at..).unwrap_or_default();
        at += match byte {
            b'\'' | b'"' | b'`' => quoted(rest, *byte, with(BACKSLASH_ESCAPES)),
            b'[' if with(BRACKET_NAMES) => quoted(rest, b']', false),
            b'#' if with(HASH_COMMENTS) => until(rest, b"\n"),
            b'-' if rest.starts_with(b"--") => until(rest, b"\n"),
            b'/' if rest.starts_with(b"//") && with(SLASH_COMMENTS) => until(rest, b"\n"),
            b'/' if rest.starts_with(b"/*") => 2 + until(rest.get(2..).unwrap_or_default(), b"*/"),
            b'$' => dollar_quoted(rest),
            b'(' => {
                depth += 1;
                1
            }
            b')' => {
                depth = depth.saturating_sub(1);
                1
            }
            _ => 1,
        };
    }
    depth > 0
}

fn until(rest: &[u8], end: &[u8]) -> usize {
    rest.windows(end.len())
        .position(|window| window == end)
        .map_or(rest.len(), |found| found + end.len())
}

fn quoted(rest: &[u8], end: u8, escapes: bool) -> usize {
    let mut at = 1;
    while let Some(byte) = rest.get(at) {
        at += 1;
        if escapes && *byte == b'\\' {
            at += 1;
        } else if *byte == end {
            return at;
        }
    }
    rest.len()
}

fn dollar_quoted(rest: &[u8]) -> usize {
    let name = rest
        .iter()
        .skip(1)
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
        .count();
    let tag = rest.get(..name + 2).unwrap_or_default();
    if tag.last() != Some(&b'$') || tag.get(1).is_some_and(u8::is_ascii_digit) {
        return 1;
    }
    tag.len() + until(rest.get(tag.len()..).unwrap_or_default(), tag)
}

#[cfg(test)]
mod tests {
    use super::never_closed;

    #[test]
    fn only_a_bracket_that_is_open_in_every_reading_counts() {
        for text in [
            "select from where ((;",
            "select a from b where (c = 1;\nselect ')';",
            "select (a -- )\n;",
            "select (a /* ) */;",
            "select ($$ ) $$;",
            "select \u{e9}t\u{e9}, (",
        ] {
            assert!(never_closed(text), "{text}");
        }
        for text in [
            "",
            "select (a);",
            "select 'it\\'s (';",
            "select '(\\'",
            "# note (\nselect 1;",
            "// note (\nselect 1;",
            "select [odd ( name] from t;",
            "select '(' || \"(\" || `(`;",
            "select $body$ ( $body$;",
            "PROMPT a list (first\nselect 1;",
            "REM a list (first\nselect 1;",
            "\\echo (\nselect 1;",
            "COPY t (a) FROM stdin;\n:(\n\\.\n",
            "select q'[it's (]' from dual;",
            "select a) from b;",
            "'",
            "$",
            "[",
            "/*",
        ] {
            assert!(!never_closed(text), "{text}");
        }
    }
}
