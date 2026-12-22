use oxc_markdown_parser::decode;

const LEGACY: &str = " AElig AMP Aacute Acirc Agrave Aring Atilde Auml COPY Ccedil ETH Eacute Ecirc Egrave Euml GT Iacute Icirc Igrave Iuml LT Ntilde Oacute Ocirc Ograve Oslash Otilde Ouml QUOT REG THORN Uacute Ucirc Ugrave Uuml Yacute aacute acirc acute aelig agrave amp aring atilde auml brvbar ccedil cedil cent copy curren deg divide eacute ecirc egrave eth euml frac12 frac14 frac34 gt iacute icirc iexcl igrave iquest iuml laquo lt macr micro middot nbsp not ntilde oacute ocirc ograve ordf ordm oslash otilde ouml para plusmn pound quot raquo reg sect shy sup1 sup2 sup3 szlig thorn times uacute ucirc ugrave uml uuml yacute yen yuml ";

const WINDOWS_1252: [u32; 32] = [
    0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039,
    0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC,
    0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178,
];

fn named(name: &str) -> Option<String> {
    decode::entity(&format!("&{name};"), 0).map(|(value, _)| value.into_owned())
}

fn numeric(digits: &str, radix: u32) -> char {
    let code = u32::from_str_radix(digits, radix).unwrap_or(u32::MAX);
    let code = match code {
        0 => 0xFFFD,
        0x80..=0x9F => WINDOWS_1252[code as usize - 0x80],
        _ => code,
    };
    char::from_u32(code).unwrap_or('\u{FFFD}')
}

fn reference(value: &str, at: usize, unterminated: bool) -> Option<(String, usize)> {
    let bytes = value.as_bytes();
    if bytes.get(at + 1) == Some(&b'#') {
        let hex = matches!(bytes.get(at + 2), Some(b'x' | b'X'));
        let start = if hex { at + 3 } else { at + 2 };
        let radix = if hex { 16 } else { 10 };
        let len = bytes[start.min(bytes.len())..]
            .iter()
            .take_while(|b| char::from(**b).is_digit(radix))
            .count();
        let end = start + len;
        let terminated = bytes.get(end) == Some(&b';');
        if len == 0 || (!terminated && !unterminated) {
            return None;
        }
        return Some((
            numeric(&value[start..end], radix).to_string(),
            end + usize::from(terminated),
        ));
    }
    let start = at + 1;
    let len = bytes[start..].iter().take_while(|b| b.is_ascii_alphanumeric()).count();
    let end = start + len;
    let terminated = bytes.get(end) == Some(&b';');
    if len == 0 || (!terminated && !unterminated) {
        return None;
    }
    if terminated && let Some(found) = named(&value[start..end]) {
        return Some((found, end + 1));
    }
    (2..=len.min(6)).rev().find_map(|len| {
        let name = &value[start..start + len];
        LEGACY
            .contains(&format!(" {name} "))
            .then(|| named(name))
            .flatten()
            .map(|found| (found, start + len))
    })
}

pub struct Piece<'a> {
    pub source: &'a str,
    pub value: Option<String>,
}

pub fn pieces(value: &str, unterminated: bool) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while let Some(found) = memchr::memchr(b'&', &value.as_bytes()[index..]) {
        let at = index + found;
        if let Some((decoded, end)) = reference(value, at, unterminated) {
            if start < at {
                out.push(Piece { source: &value[start..at], value: None });
            }
            out.push(Piece { source: &value[at..end], value: Some(decoded) });
            start = end;
            index = end;
        } else {
            index = at + 1;
        }
    }
    if start < value.len() {
        out.push(Piece { source: &value[start..], value: None });
    }
    out
}

pub fn decode(value: &str, unterminated: bool) -> String {
    pieces(value, unterminated)
        .into_iter()
        .map(|piece| piece.value.unwrap_or_else(|| piece.source.to_string()))
        .collect()
}

pub fn is_escapable(byte: u8) -> bool {
    byte.is_ascii_punctuation() || byte == b'\n'
}

pub fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next_if(|next| next.is_ascii() && is_escapable(*next as u8)) {
            Some(next) => out.push(next),
            None => out.push('\\'),
        }
    }
    out
}

pub fn decode_escaped(value: &str, unterminated: bool) -> String {
    decode(&unescape(value), unterminated)
}
