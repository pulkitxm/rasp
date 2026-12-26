use serde::de::DeserializeOwned;

const DEEPEST: usize = 500;

pub(crate) fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, json5::Error> {
    if is_too_deep(text.as_bytes()) {
        return Err(serde::de::Error::custom(format!(
            "nested more than {DEEPEST} levels deep, too deep to read"
        )));
    }
    json5::from_str(text)
}

fn is_too_deep(bytes: &[u8]) -> bool {
    let (mut depth, mut at) = (0_usize, 0_usize);
    while let Some(&byte) = bytes.get(at) {
        let rest = bytes.get(at..).unwrap_or_default();
        let next = rest.get(1);
        at += match byte {
            b'[' | b'{' => {
                depth += 1;
                if depth > DEEPEST {
                    return true;
                }
                1
            }
            b']' | b'}' => {
                depth = depth.saturating_sub(1);
                1
            }
            b'"' | b'\'' => string(rest, byte),
            b'/' if next == Some(&b'/') => line(rest),
            b'/' if next == Some(&b'*') => {
                let inner = rest.get(2..).unwrap_or_default();
                memchr::memmem::find(inner, b"*/").map_or(rest.len(), |end| end + 4)
            }
            _ => 1,
        };
    }
    false
}

fn line(rest: &[u8]) -> usize {
    let end = memchr::memchr2(b'\n', b'\r', rest).unwrap_or(rest.len());
    let own = rest.get(..end).unwrap_or(rest);
    memchr::memchr_iter(0xe2, own)
        .find(|at| {
            let sign = own.get(*at..*at + 3);
            sign.is_some_and(|sign| {
                [*b"\xe2\x80\xa8", *b"\xe2\x80\xa9"]
                    .iter()
                    .any(|end| sign == end)
            })
        })
        .unwrap_or(end)
}

fn string(rest: &[u8], quote: u8) -> usize {
    let mut at = 1;
    while let Some(found) = rest
        .get(at..)
        .and_then(|rest| memchr::memchr2(quote, b'\\', rest))
    {
        at += found;
        if rest.get(at) == Some(&quote) {
            return at + 1;
        }
        at += 2;
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::{DEEPEST, from_str};

    fn nested(levels: usize) -> [String; 3] {
        [("[", "]"), ("{a:", "}"), ("[/* [ */", "]")]
            .map(|(open, close)| format!("{}1{}", open.repeat(levels), close.repeat(levels)))
    }

    #[test]
    fn only_text_beyond_the_limit_is_refused() {
        for text in nested(DEEPEST) {
            assert!(from_str::<Value>(&text).is_ok(), "{text}");
        }
        for text in nested(DEEPEST + 1).into_iter().chain(nested(200_000)) {
            let error = from_str::<Value>(&text).unwrap_err().to_string();
            assert!(
                error.contains("nested more than 500 levels deep"),
                "{error}"
            );
        }
    }

    #[test]
    fn a_comment_does_not_end_with_its_own_star() {
        let [deep, ..] = nested(DEEPEST + 1);
        for quote in ['"', '\''] {
            let error = from_str::<Value>(&format!("/*/ {quote} */{deep}")).unwrap_err();
            assert!(error.to_string().contains("nested more than"), "{error}");
        }
        let brackets = "[".repeat(DEEPEST * 3);
        let read = from_str::<Value>(&format!("/*/{brackets}*/[1]")).unwrap();
        assert_eq!(read, serde_json::json!([1]));
    }

    #[test]
    fn every_sign_that_ends_a_line_ends_a_comment() {
        for end in ["\n", "\r", "\u{2028}", "\u{2029}"] {
            for start in ["// a", "// \u{2026} \u{e9}"] {
                let [deep, ..] = nested(200_000);
                let error = from_str::<Value>(&format!("{start}{end}{deep}")).unwrap_err();
                assert!(error.to_string().contains("nested more than"), "{error}");
                let read = from_str::<Value>(&format!("{start}{end}[1]"));
                assert!(read.is_ok(), "{end:?}");
            }
        }
    }

    #[test]
    fn brackets_in_strings_and_comments_do_not_count() {
        let brackets = "[".repeat(DEEPEST * 3);
        for text in [
            format!("[\"{brackets}\"]"),
            format!("['\\'{brackets}']"),
            format!("[1]//{brackets}\n"),
            format!("/*{brackets}*/[1]"),
        ] {
            assert!(from_str::<Value>(&text).is_ok(), "{text}");
        }
    }
}
