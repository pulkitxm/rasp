pub(super) fn string(text: &str) -> String {
    let text = unicode(text);
    if let Some(inner) = text
        .strip_prefix("\"\"\"")
        .and_then(|text| text.strip_suffix("\"\"\""))
    {
        return escapes(&block(inner));
    }
    let inner = text.strip_prefix('"').unwrap_or(&text);
    escapes(inner.strip_suffix('"').unwrap_or(inner))
}

fn block(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let body = text.split_once('\n').map_or("", |(_, body)| body);
    let lines: Vec<&str> = body.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    let indent = lines
        .iter()
        .enumerate()
        .filter(|(index, line)| *index == last || !line.trim().is_empty())
        .map(|(_, line)| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = lines
        .iter()
        .map(|line| line.get(indent..).unwrap_or("").trim_end())
        .collect();
    lines.join("\n")
}

pub(super) fn unicode(text: &str) -> String {
    if !text.contains("\\u") {
        return text.to_owned();
    }
    let mut units: Vec<u16> = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut buffer = [0; 2];
    while let Some(c) = chars.next() {
        if c != '\\' {
            units.extend_from_slice(c.encode_utf16(&mut buffer));
        } else if chars.peek() == Some(&'u') {
            while chars.next_if_eq(&'u').is_some() {}
            let mut value = 0;
            for _ in 0..4 {
                let Some(digit) = chars.next_if(char::is_ascii_hexdigit) else {
                    break;
                };
                value = value * 16 + u16::try_from(digit.to_digit(16).unwrap_or(0)).unwrap_or(0);
            }
            units.push(value);
        } else {
            units.push(u16::from(b'\\'));
            if let Some(next) = chars.next() {
                units.extend_from_slice(next.encode_utf16(&mut buffer));
            }
        }
    }
    char::decode_utf16(units)
        .map(|unit| unit.unwrap_or('?'))
        .collect()
}

fn escapes(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('s') => out.push(' '),
            Some('\n') | None => {}
            Some(first @ '0'..='7') => {
                let mut value = first.to_digit(8).unwrap_or(0);
                let more = if first <= '3' { 2 } else { 1 };
                for _ in 0..more {
                    let Some(digit) = chars.peek().and_then(|c| c.to_digit(8)) else {
                        break;
                    };
                    value = value * 8 + digit;
                    _ = chars.next();
                }
                out.extend(char::from_u32(value));
            }
            Some(other) => out.push(other),
        }
    }
    out
}

pub(super) fn octal(text: &str) -> Option<u64> {
    let digits = text.trim_end_matches(['l', 'L']);
    let rest = digits.strip_prefix('0')?;
    if rest.is_empty() || rest.starts_with(['x', 'X', 'b', 'B']) {
        return None;
    }
    let mut value = 0_u64;
    for digit in rest.chars().filter_map(|c| c.to_digit(8)) {
        value = value.saturating_mul(8).saturating_add(u64::from(digit));
    }
    Some(value)
}
