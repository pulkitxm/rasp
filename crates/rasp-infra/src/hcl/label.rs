use std::borrow::Cow;

pub(super) fn canonical_label(text: &str) -> Cow<'_, str> {
    if text
        .chars()
        .all(|character| character != '\\' && is_printable(character))
    {
        return Cow::Borrowed(text);
    }
    Cow::Owned(encode(&decode(text)))
}

fn is_printable(character: char) -> bool {
    character == ' '
        || character.is_ascii_graphic()
        || (!character.is_ascii()
            && !format!("a{character}")
                .escape_debug()
                .any(|part| part == '\\'))
}

pub(crate) fn decode(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        rest = rest.get(character.len_utf8()..).unwrap_or_default();
        if matches!(character, '$' | '%') {
            output.push(character);
            if let Some(tail) = rest.strip_prefix(character)
                && tail.starts_with('{')
            {
                rest = tail;
            }
            continue;
        }
        if character != '\\' {
            output.push(character);
            continue;
        }
        let Some(escape) = rest.chars().next() else {
            break;
        };
        rest = rest.get(escape.len_utf8()..).unwrap_or_default();
        let digits = match escape {
            'n' => {
                output.push('\n');
                continue;
            }
            'r' => {
                output.push('\r');
                continue;
            }
            't' => {
                output.push('\t');
                continue;
            }
            'u' => 4,
            'U' => 8,
            other => {
                output.push(other);
                continue;
            }
        };
        let (hex, tail) = rest.split_at_checked(digits).unwrap_or((rest, ""));
        rest = tail;
        output.extend(u32::from_str_radix(hex, 16).ok().and_then(char::from_u32));
    }
    output
}

fn encode(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '$' | '%' => {
                output.push(character);
                if characters.peek() == Some(&'{') {
                    output.push(character);
                }
            }
            _ if is_printable(character) => output.push(character),
            _ => {
                let code = u32::from(character);
                let (prefix, digits) = if code > 0xffff { ('U', 8) } else { ('u', 4) };
                output.extend(['\\', prefix]);
                output.extend(
                    (0..digits)
                        .rev()
                        .filter_map(|digit| char::from_digit((code >> (digit * 4)) & 0xf, 16)),
                );
            }
        }
    }
    output
}
