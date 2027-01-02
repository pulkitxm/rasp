use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

const START: usize = 1024;

fn after<'a>(text: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let at = text.windows(name.len()).position(|part| part == name)?;
    text.get(at + name.len()..)
}

fn label(tag: &[u8]) -> Option<&[u8]> {
    let value = after(tag, b"charset")?.trim_ascii_start();
    let value = value.strip_prefix(b"=")?.trim_ascii_start();
    let is_end =
        |byte: &u8| matches!(byte, b'"' | b'\'' | b';' | b'/') || byte.is_ascii_whitespace();
    value.split(is_end).find(|part| !part.is_empty())
}

fn named_inside(bytes: &[u8]) -> Option<&'static Encoding> {
    let start = bytes.get(..START).unwrap_or(bytes).to_ascii_lowercase();
    let mut rest = start.as_slice();
    while let Some(tag) = after(rest, b"<meta") {
        let tag = tag.split(|byte| *byte == b'>').next().unwrap_or_default();
        if let Some(named) = label(tag).and_then(Encoding::for_label_no_replacement) {
            let is_wide = [UTF_16LE, UTF_16BE].contains(&named);
            return Some(if is_wide { UTF_8 } else { named });
        }
        rest = after(rest, b"<meta")?;
    }
    None
}

fn guessed(lossy: &str) -> &'static Encoding {
    let outside = || lossy.chars().filter(|c| !c.is_ascii());
    let broken = outside()
        .filter(|c| *c == char::REPLACEMENT_CHARACTER)
        .count();
    if outside().count() > broken * 2 {
        UTF_8
    } else {
        WINDOWS_1252
    }
}

pub(crate) fn of_type(given: &str) -> Option<&'static Encoding> {
    given.split(';').skip(1).find_map(|part| {
        let (name, label) = part.split_once('=')?;
        let is_charset = name.trim().eq_ignore_ascii_case("charset");
        let label = label.trim().trim_matches(['"', '\'']);
        Encoding::for_label_no_replacement(label.as_bytes()).filter(|_| is_charset)
    })
}

pub(crate) fn text(bytes: &[u8], given: Option<&'static Encoding>) -> String {
    let (encoding, mark) =
        Encoding::for_bom(bytes).map_or((given, 0), |(it, mark)| (Some(it), mark));
    let bytes = bytes.get(mark..).unwrap_or_default();
    let named = encoding.or_else(|| named_inside(bytes));
    if encoding.is_none()
        && (named.is_none() || !bytes.is_ascii())
        && let Ok(text) = std::str::from_utf8(bytes)
    {
        return text.to_owned();
    }
    let encoding = named.unwrap_or_else(|| guessed(&String::from_utf8_lossy(bytes)));
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_read_in_its_own_charset() {
        let latin = b"<p id=\"gr\xfc\xdfe\">";
        let wanted = "<p id=\"gr\u{fc}\u{df}e\">";
        let named = [b"<meta charset=\"ISO-8859-1\">".as_slice(), latin].concat();
        let wide: Vec<u8> = wanted.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let marked = [b"\xff\xfe".as_slice(), &wide].concat();
        assert_eq!(text(latin, None), wanted);
        assert_eq!(
            text(latin, of_type("text/html; Charset=\"latin1\"")),
            wanted
        );
        assert!(text(&named, None).ends_with(wanted));
        assert_eq!(text(wanted.as_bytes(), None), wanted);
        assert_eq!(text(&marked, None), wanted);
        assert_eq!(text(&wide, of_type("text/html;charset=utf-16le")), wanted);
        let wanted = "<p id=\"\u{3042}\u{3044}\">";
        for (head, label) in [
            ("<meta charset='shift_jis'>", "shift_jis"),
            ("<meta charset = \"Shift_JIS\">", "shift_jis"),
            ("<meta name=a><meta charset=euc-jp>", "euc-jp"),
            (
                "<script charset=\"utf-8\"></script><meta charset=\"shift_jis\">",
                "shift_jis",
            ),
            ("<meta charset=\"iso-2022-jp\">", "iso-2022-jp"),
            (
                "<meta http-equiv=a content=\"text/html; charset=euc-jp\">",
                "euc-jp",
            ),
        ] {
            let encoding = Encoding::for_label(label.as_bytes()).unwrap();
            let page = [head.as_bytes(), &encoding.encode(wanted).0].concat();
            assert!(text(&page, None).ends_with(wanted), "{head}");
        }
        let wrong = format!("<meta charset=latin1>{wanted}");
        assert_eq!(text(wrong.as_bytes(), None), wrong);
        assert!(of_type("text/html; charset=iso-2022-kr").is_none());
        let wanted = "<p id=\"gr\u{fc}\u{df}e\">";
        let stray = [wanted.as_bytes(), b"\xff"].concat();
        assert!(text(&stray, None).starts_with(wanted));
        assert!(of_type("text/html").is_none() && of_type("text/html; x=latin1").is_none());
    }
}
