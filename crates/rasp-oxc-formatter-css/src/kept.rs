use cow_utils::CowUtils;
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::FormatElement;

const LOST_SIGN: &str = "lost-sign";
const SIGNS: &[u8] = b"{}()[]><~#@=%&!|^$:*?`/_";

/// # Errors
/// Names a sign or letter that stands in one text more often than in the other.
/// Blanks, commas, semicolons, quotes, backslashes, digits, dots and page marks are free to change.
pub fn keeps_signs(before: &str, after: &str) -> Result<(), OxcDiagnostic> {
    if before == after {
        return Ok(());
    }
    let Some(sign) = changed_sign(before, after) else { return Ok(()) };
    let marks = ["<!--", "-->"];
    let without = |text: &str| {
        marks.iter().fold(text.to_owned(), |text, mark| text.cow_replace(mark, "").into_owned())
    };
    let holds_marks = marks.iter().any(|mark| before.contains(mark));
    if holds_marks && changed_sign(&without(before), &without(after)).is_none() {
        return Ok(());
    }
    let message = format!("formatting would change how often `{sign}` stands here");
    Err(OxcDiagnostic::error(message).with_error_code("css", LOST_SIGN))
}

pub fn is_lost_sign(error: &OxcDiagnostic) -> bool {
    error.code.number.as_deref() == Some(LOST_SIGN)
}

/// [`keeps_signs`] for a part that its host prints
pub fn part_keeps_signs(before: &str, after: &[FormatElement<'_>]) -> Result<(), OxcDiagnostic> {
    let mut more = [0; 256];
    add(&mut more, before);
    each_text(after, &mut |text| remove(&mut more, text));
    if named(&more, before, "").is_none() {
        return Ok(());
    }
    let mut printed = String::new();
    each_text(after, &mut |text| printed.push_str(text));
    keeps_signs(before, &printed)
}

fn changed_sign(before: &str, after: &str) -> Option<char> {
    let mut more = [0; 256];
    add(&mut more, before);
    remove(&mut more, after);
    named(&more, before, after)
}

fn each_text(elements: &[FormatElement<'_>], visit: &mut impl FnMut(&str)) {
    for element in elements {
        match element {
            FormatElement::Token { text } | FormatElement::Text { text, .. } => visit(text),
            FormatElement::Interned(inner) => each_text(inner, visit),
            _ => {}
        }
    }
}

fn add(more: &mut [u32; 256], text: &str) {
    for &byte in text.as_bytes() {
        more[usize::from(byte)] = more[usize::from(byte)].wrapping_add(1);
    }
}

fn remove(more: &mut [u32; 256], text: &str) {
    for &byte in text.as_bytes() {
        more[usize::from(byte)] = more[usize::from(byte)].wrapping_sub(1);
    }
}

fn named(more: &[u32; 256], before: &str, after: &str) -> Option<char> {
    let differs = |byte: u8| more[usize::from(byte)] != 0;
    if let Some(&sign) = SIGNS.iter().find(|&&sign| differs(sign)) {
        return Some(char::from(sign));
    }
    let moved = |bytes: [u8; 2]| {
        let sum = bytes.iter().fold(0_u32, |sum, &byte| sum.wrapping_add(more[usize::from(byte)]));
        sum.cast_signed().unsigned_abs()
    };
    if let Some(letter) = (b'a'..=b'z')
        .find(|&letter| letter != b'e' && moved([letter, letter.to_ascii_uppercase()]) != 0)
    {
        return Some(char::from(letter));
    }
    if (0x80..=0xff).any(differs) {
        return before
            .chars()
            .chain(after.chars())
            .find(|&c| !c.is_ascii() && before.matches(c).count() != after.matches(c).count())
            .or(Some(char::REPLACEMENT_CHARACTER));
    }
    if moved([b'-', b'\0']) > moved([b'e', b'E']) {
        return Some('-');
    }
    let powers = || before.matches("e+").count() + before.matches("E+").count();
    let plus = moved([b'+', b'\0']) as usize;
    (plus > 0 && plus > powers()).then_some('+')
}

#[cfg(test)]
mod tests {
    use super::keeps_signs;

    #[test]
    fn a_lost_sign_or_name_is_named() {
        for (before, after, lost) in [
            ("a>{}", "a {\n}\n", '>'),
            ("<!-- a>{} -->", "a {\n}\n", '>'),
            ("a{b:c%}", "a {\n  b: c;\n}\n", '%'),
            ("a{b: c}", "a {\n  b: cé;\n}\n", 'é'),
            ("a{b:1 - 2}", "a {\n  b: 1 2;\n}\n", '-'),
            ("a{b:1 + 2}", "a {\n  b: 1 2;\n}\n", '+'),
            ("a{b: cd}", "a {\n  b: c;\n}\n", 'd'),
            ("a{b: cé}", "a {\n  b: c;\n}\n", 'é'),
        ] {
            let error = keeps_signs(before, after).unwrap_err().to_string();
            assert!(error.contains(&format!("`{lost}`")), "{before}");
        }
    }

    #[test]
    fn a_shorter_number_loses_nothing() {
        for (before, after) in [
            ("a{b:1E+3}", "a {\n  b: 1e3;\n}\n"),
            ("a{b:1.50e-0PX}", "a {\n  b: 1.5px;\n}\n"),
            ("<!--\na{b: c}\n-->\n", "a {\n  b: c;\n}\n"),
            ("a{b:'c'}", "a {\n  b: \"c\";\n}\n"),
        ] {
            assert!(keeps_signs(before, after).is_ok(), "{before}");
        }
    }
}
