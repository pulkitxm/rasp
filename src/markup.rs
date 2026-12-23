type Span = (usize, usize);

pub(crate) struct Markup {
    pub(crate) attributes: Vec<Span>,
    pub(crate) comments: Vec<Span>,
    pub(crate) instructions: Vec<Span>,
    pub(crate) text: Vec<Span>,
}

const RAW: &[&str] = &["script", "style"];

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> usize {
    crate::comments::position(bytes, from, needle).map_or(bytes.len(), |at| at + needle.len())
}

fn raw_end(bytes: &[u8], open: usize, end: usize) -> Option<usize> {
    let name = |at: usize| {
        let rest = bytes.get(at..)?;
        RAW.iter().find(|name| {
            rest.get(..name.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(name.as_bytes()))
                && !rest
                    .get(name.len())
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || b"-_:.".contains(byte))
        })
    };
    let raw = name(open + 1)?;
    let mut from = end;
    while let Some(close) = crate::comments::position(bytes, from, b"</") {
        if name(close + 2) == Some(raw) {
            return Some(close);
        }
        from = close + 2;
    }
    Some(bytes.len())
}

pub(crate) fn scan(source: &str, is_page: bool) -> Markup {
    let bytes = source.as_bytes();
    let keeps_blanks = !is_page
        && (source.contains("xml:space")
            || (source.contains("XSL/Transform") && source.contains(":text")));
    let push_text = |start: usize, end: usize, text: &mut Vec<Span>| {
        let part = source.get(start..end).unwrap_or("");
        if !part.is_empty() && (keeps_blanks || !part.trim().is_empty()) {
            text.push((start, end));
        }
    };
    let mut found = Markup {
        attributes: Vec::new(),
        comments: Vec::new(),
        instructions: Vec::new(),
        text: Vec::new(),
    };
    let mut text_start = 0;
    let mut i = 0;
    while let Some(open) = crate::comments::position(bytes, i, b"<") {
        let rest = bytes.get(open..).unwrap_or(&[]);
        let end = if rest.starts_with(b"<!--") {
            let end = find(bytes, open + 4, b"-->");
            found.comments.push((open, end));
            end
        } else if rest.starts_with(b"<![CDATA[") {
            let end = find(bytes, open, b"]]>");
            found.attributes.push((open, end));
            end
        } else if rest.starts_with(b"<?") {
            let end = find(bytes, open, b"?>");
            found.instructions.push((open, end));
            end
        } else if rest.get(1).is_some_and(|byte| {
            byte.is_ascii_alphabetic() || matches!(byte, b'/' | b'!' | b'_' | b':')
        }) {
            let end = tag(bytes, open + 1, &mut found.attributes);
            is_page
                .then(|| raw_end(bytes, open, end))
                .flatten()
                .unwrap_or(end)
        } else {
            i = open + 1;
            continue;
        };
        push_text(text_start, open, &mut found.text);
        text_start = end;
        i = end;
    }
    push_text(text_start, bytes.len(), &mut found.text);
    found
}

fn tag(bytes: &[u8], from: usize, attributes: &mut Vec<Span>) -> usize {
    let mut i = from;
    let mut previous = b' ';
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b'>' => return i + 1,
            b'"' | b'\'' if matches!(previous, b'=') || previous.is_ascii_whitespace() => {
                let end = find(bytes, i + 1, &[byte]);
                attributes.push((i, end));
                previous = byte;
                i = end;
                continue;
            }
            b'{' => {
                let end = braces(bytes, i);
                attributes.push((i, end));
                previous = byte;
                i = end;
                continue;
            }
            _ => {}
        }
        if !byte.is_ascii_whitespace() || previous != b'=' {
            previous = byte;
        }
        i += 1;
    }
    bytes.len()
}

fn braces(bytes: &[u8], from: usize) -> usize {
    let mut open = 0_usize;
    let mut i = from;
    while let Some(&byte) = bytes.get(i) {
        match byte {
            b'{' => open += 1,
            b'}' if open <= 1 => return i + 1,
            b'}' => open -= 1,
            b'"' | b'\'' | b'`' => {
                i = find(bytes, i + 1, &[byte]);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn attributes_comments_and_text_are_told_apart() {
        let source = "<a b=\"<!-- c -->\" d = 'e>' f={g => \"}\"}>h<!-- i --> <j/>\n<![CDATA[k]]>it's 1 < 2</a>\n";
        let found = scan(source, true);
        let cut = |spans: &[(usize, usize)]| -> Vec<String> {
            spans
                .iter()
                .map(|&(start, end)| source.get(start..end).unwrap().to_owned())
                .collect()
        };
        assert_eq!(
            cut(&found.attributes),
            ["\"<!-- c -->\"", "'e>'", "{g => \"}\"}", "<![CDATA[k]]>"]
        );
        assert_eq!(cut(&found.comments), ["<!-- i -->"]);
        assert_eq!(cut(&found.text), ["h", "it's 1 < 2"]);
    }
}
