const IDENTIFIER_START: u8 = 0x01;
const IDENTIFIER_CONTINUE: u8 = 0x02;
const DECIMAL: u8 = 0x04;
const HEX: u8 = 0x08;
const LETTER: u8 = 0x10;

const CHARACTER_INFO: [u8; 256] = character_info();

const fn character_info() -> [u8; 256] {
    let mut table = [0; 256];
    let mut byte: u8 = 0;
    let mut remaining = table.as_mut_slice();
    while let Some((info, rest)) = remaining.split_first_mut() {
        *info = match byte {
            b'0'..=b'9' => IDENTIFIER_CONTINUE | DECIMAL | HEX,
            b'A'..=b'F' | b'a'..=b'f' => IDENTIFIER_START | IDENTIFIER_CONTINUE | HEX | LETTER,
            b'G'..=b'Z' | b'g'..=b'z' => IDENTIFIER_START | IDENTIFIER_CONTINUE | LETTER,
            b'_' => IDENTIFIER_START | IDENTIFIER_CONTINUE,
            b'$' => IDENTIFIER_CONTINUE,
            _ => 0,
        };
        byte = byte.wrapping_add(1);
        remaining = rest;
    }
    table
}

const fn has_info(byte: u8, info: u8) -> bool {
    match CHARACTER_INFO.split_at_checked(byte as usize) {
        Some((_, [found, ..])) => *found & info != 0,
        _ => false,
    }
}

pub const fn is_ascii_identifier_start(byte: u8) -> bool {
    has_info(byte, IDENTIFIER_START)
}

pub const fn is_ascii_identifier_continue(byte: u8) -> bool {
    has_info(byte, IDENTIFIER_CONTINUE)
}

pub const fn is_digit(byte: u8) -> bool {
    has_info(byte, DECIMAL)
}

pub const fn is_hex_digit(byte: u8) -> bool {
    has_info(byte, HEX)
}

pub const fn is_letter(byte: u8) -> bool {
    has_info(byte, LETTER)
}

pub const fn is_unprintable_ascii(scalar: char) -> bool {
    matches!(scalar, '\0'..='\u{1F}' | '\u{7F}')
}

pub const fn is_valid_identifier_continuation(scalar: char) -> bool {
    if scalar.is_ascii() {
        return is_ascii_identifier_continue(scalar as u8);
    }
    let value = scalar as u32;
    matches!(
        value,
        0x00A8
            | 0x00AA
            | 0x00AD
            | 0x00AF
            | 0x00B2..=0x00B5
            | 0x00B7..=0x00BA
            | 0x00BC..=0x00BE
            | 0x00C0..=0x00D6
            | 0x00D8..=0x00F6
            | 0x00F8..=0x167F
            | 0x1681..=0x180D
            | 0x180F..=0x1FFF
            | 0x200B..=0x200D
            | 0x202A..=0x202E
            | 0x203F..=0x2040
            | 0x2054
            | 0x2060..=0x218F
            | 0x2460..=0x24FF
            | 0x2776..=0x2793
            | 0x2C00..=0x2DFF
            | 0x2E80..=0x2FFF
            | 0x3004..=0x3007
            | 0x3021..=0x302F
            | 0x3031..=0xD7FF
            | 0xF900..=0xFD3D
            | 0xFD40..=0xFDCF
            | 0xFDF0..=0xFE44
            | 0xFE47..=0xFFF8
    ) || (value >= 0x10000 && value <= 0xEFFFD && value & 0xFFFF <= 0xFFFD)
}

pub const fn is_valid_identifier_start(scalar: char) -> bool {
    if scalar.is_ascii() {
        return is_ascii_identifier_start(scalar as u8);
    }
    is_valid_identifier_continuation(scalar)
        && !matches!(
            scalar as u32,
            0x0300..=0x036F | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
        )
}

pub const fn is_forbidden_raw_identifier_whitespace(scalar: char) -> bool {
    matches!(
        scalar as u32,
        0x0009..=0x000D
            | 0x0085
            | 0x00A0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028..=0x2029
            | 0x202F
            | 0x205F
            | 0x3000
    )
}

pub const fn is_permitted_raw_identifier_whitespace(scalar: char) -> bool {
    matches!(scalar, ' ' | '\u{200E}' | '\u{200F}')
}

pub const fn is_operator_start(scalar: char) -> bool {
    matches!(
        scalar,
        '/' | '=' | '-' | '+' | '*' | '%' | '<' | '>' | '!' | '&' | '|' | '^' | '~' | '.' | '?'
    ) || matches!(
        scalar as u32,
        0x00A1..=0x00A7
            | 0x00A9
            | 0x00AB
            | 0x00AC
            | 0x00AE
            | 0x00B0
            | 0x00B1
            | 0x00B6
            | 0x00BB
            | 0x00BF
            | 0x00D7
            | 0x00F7
            | 0x2016
            | 0x2017
            | 0x2020..=0x2027
            | 0x2030..=0x203E
            | 0x2041..=0x2053
            | 0x2055..=0x205E
            | 0x2190..=0x23FF
            | 0x2500..=0x2775
            | 0x2794..=0x2BFF
            | 0x2E00..=0x2E7F
            | 0x3001..=0x3003
            | 0x3008..=0x3030
    )
}

pub const fn is_operator_continuation(scalar: char) -> bool {
    is_operator_start(scalar)
        || matches!(
            scalar as u32,
            0x0300..=0x036F
                | 0x1DC0..=0x1DFF
                | 0x20D0..=0x20FF
                | 0xFE00..=0xFE0F
                | 0xFE20..=0xFE2F
                | 0xE0100..=0xE01EF
        )
}
