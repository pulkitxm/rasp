use serde_json::Value;

const DEEPEST: usize = 100;

pub(crate) fn parse(text: &str) -> Option<Value> {
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text).ok().or_else(|| {
        (!is_too_deep(text))
            .then(|| json5::from_str(text).ok())
            .flatten()
    })
}

pub(crate) fn is_too_deep(text: &str) -> bool {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut rest = text;
    while let Some(byte) = rest.bytes().next() {
        let comment = match rest.as_bytes() {
            [b'/', b'/', ..] if quote.is_none() => rest.find(['\n', '\r', '\u{2028}', '\u{2029}']),
            [b'/', b'*', ..] if quote.is_none() => rest
                .get(2..)
                .and_then(|inner| inner.find("*/"))
                .map(|at| at + 4),
            _ => Some(0),
        };
        let Some(end) = comment else {
            return false;
        };
        let length = rest.chars().next().map_or(1, char::len_utf8);
        rest = rest.get(end.max(length)..).unwrap_or_default();
        if end > 0 {
            continue;
        }
        match byte {
            b'\\' if quote.is_some() => {
                let escaped = if rest.starts_with("\r\n") {
                    2
                } else {
                    rest.chars().next().map_or(0, char::len_utf8)
                };
                rest = rest.get(escaped..).unwrap_or_default();
            }
            b'\n' | b'\r' => quote = None,
            _ if quote == Some(byte) => quote = None,
            _ if quote.is_some() => {}
            b'"' | b'\'' => quote = Some(byte),
            b'[' | b'{' => {
                depth += 1;
                if depth > DEEPEST {
                    return true;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{is_too_deep, parse};

    #[test]
    fn deep_text_is_refused_and_lenient_text_is_read() {
        assert!(is_too_deep(&"[".repeat(200_000)));
        assert!(parse(&"[".repeat(200_000)).is_none());
        assert!(parse(&format!("// don't\n{}", "{a:".repeat(200_000))).is_none());
        for before in [
            "/* \" */",
            "/* don't */",
            "// don't\r",
            "// '\u{2028}",
            "'\\\r'",
            "/*/ \" */",
            "'x\\\r\ny',",
        ] {
            assert!(
                is_too_deep(&format!("{before}{}", "[".repeat(2000))),
                "{before}"
            );
        }
        assert!(!is_too_deep(&format!("// {}", "[".repeat(2000))));
        assert!(!is_too_deep(&format!("/*/ {} */", "[".repeat(2000))));
        let strings = format!("{{\"a\": \"{}\\\"\", }}", "[".repeat(500));
        assert!(parse(&strings).is_some(), "{strings}");
        assert!(parse("\u{feff}{ // c\n  a: 1,\n}").is_some());
        assert!(parse("{").is_none());
    }
}
