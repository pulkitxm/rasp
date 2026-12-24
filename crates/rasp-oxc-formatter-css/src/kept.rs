const SIGNS: &[u8] = b"{}()[]><~#@=%&!|^$:*?`/_";

/// A sign or letter that stands in one text more often than in the other.
/// Blanks, commas, semicolons, quotes, backslashes, digits and dots are free to change.
pub fn changed_sign(before: &str, after: &str) -> Option<char> {
    if weight(before) == weight(after) {
        return None;
    }
    let holds_page_marks = before.contains("<!--") || before.contains("-->");
    if holds_page_marks {
        let without = |text: &str| -> String {
            text.split("<!--").flat_map(|part| part.split("-->")).collect()
        };
        return changed_sign(&without(before), &without(after));
    }
    let (old, new) = (count(before), count(after));
    let differs = |byte: u8| old[usize::from(byte)] != new[usize::from(byte)];
    if let Some(&sign) = SIGNS.iter().find(|&&sign| differs(sign)) {
        return Some(char::from(sign));
    }
    let letters = |counts: &[u32; 256], letter: u8| {
        counts[usize::from(letter)] + counts[usize::from(letter.to_ascii_uppercase())]
    };
    let difference = |sign: u8| old[usize::from(sign)].abs_diff(new[usize::from(sign)]);
    if let Some(letter) = (b'a'..=b'z')
        .find(|&letter| letter != b'e' && letters(&old, letter) != letters(&new, letter))
    {
        return Some(char::from(letter));
    }
    if (0x80..=0xff).any(differs) {
        return before
            .chars()
            .find(|&c| !c.is_ascii() && before.matches(c).count() != after.matches(c).count());
    }
    let powers = letters(&old, b'e').abs_diff(letters(&new, b'e'));
    if difference(b'-') > powers {
        return Some('-');
    }
    let plus = difference(b'+') as usize;
    (plus > 0 && plus > before.matches("e+").count() + before.matches("E+").count()).then_some('+')
}

fn weight(text: &str) -> u64 {
    let (blocks, rest) = text.as_bytes().as_chunks::<256>();
    let mut last = [0; 256];
    last[..rest.len()].copy_from_slice(rest);
    blocks.iter().map(block_weight).sum::<u64>() + block_weight(&last)
}

/// At most 256 times 255, which a `u16` holds.
/// Two loops over a block compile to half the instructions of one.
fn block_weight(block: &[u8; 256]) -> u64 {
    let mut kept = *block;
    for byte in &mut kept {
        let is_free = u8::from(*byte <= b' ')
            | u8::from(*byte == b'"')
            | u8::from(*byte == b'\'')
            | u8::from(*byte & 0xfd == b',')
            | u8::from(byte.wrapping_sub(b'0') < 10)
            | u8::from(*byte == b';')
            | u8::from(*byte == b'\\');
        *byte = (*byte | ((*byte & 0x40) >> 1)) & is_free.wrapping_sub(1);
    }
    u64::from(kept.iter().fold(0_u16, |sum, &byte| sum.wrapping_add(u16::from(byte))))
}

fn count(text: &str) -> [u32; 256] {
    let mut counts = [0; 256];
    for &byte in text.as_bytes() {
        counts[usize::from(byte)] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::changed_sign;

    #[test]
    fn a_lost_sign_or_name_is_named() {
        for (before, after, lost) in [
            ("a>{}", "a {\n}\n", '>'),
            ("<!-- a>{} -->", "a {\n}\n", '>'),
            ("a{b:c%}", "a {\n  b: c;\n}\n", '%'),
            ("a{b:1 - 2}", "a {\n  b: 1 2;\n}\n", '-'),
            ("a{b:1 + 2}", "a {\n  b: 1 2;\n}\n", '+'),
            ("a{b: cd}", "a {\n  b: c;\n}\n", 'd'),
            ("a{b: cé}", "a {\n  b: c;\n}\n", 'é'),
        ] {
            assert_eq!(changed_sign(before, after), Some(lost), "{before}");
        }
    }

    #[test]
    fn a_shorter_number_loses_nothing() {
        for (before, after) in [
            ("a{b:1E+3}", "a {\n  b: 1e3;\n}\n"),
            ("a{b:1.50e-0PX}", "a {\n  b: 1.5px;\n}\n"),
            ("a{b:'c'}", "a {\n  b: \"c\";\n}\n"),
            ("<!--\na{b:c}\n-->\n", "a {\n  b: c;\n}\n"),
        ] {
            assert_eq!(changed_sign(before, after), None, "{before}");
        }
    }
}
