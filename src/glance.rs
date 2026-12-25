const BLOCK: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Glance {
    pub(crate) is_ascii: bool,
    pub(crate) may_end_in_blanks: bool,
    pub(crate) may_hold_markers: bool,
}

impl Glance {
    #[expect(
        clippy::needless_bitwise_bool,
        reason = "without branches the compiler compares many bytes at once"
    )]
    pub(crate) fn of(text: &str) -> Self {
        let bytes = text.as_bytes();
        let (mut high, mut blank, mut marker) = (0, false, false);
        let mut at = 0;
        while at < bytes.len() {
            let block = |from: usize| {
                let from = (at + from).min(bytes.len());
                bytes
                    .get(from..(from + BLOCK).min(bytes.len()))
                    .unwrap_or(&[])
            };
            let (first, second, third) = (block(0), block(1), block(2));
            high |= first.iter().fold(0, |all, byte| all | byte);
            blank |= first.iter().zip(second).fold(false, |any, (a, b)| {
                any | ((*b == b'\n') & ((*a == b' ') | (*a == b'\t') | (*a == b'\r')))
            });
            marker |= first
                .iter()
                .zip(second)
                .zip(third)
                .fold(false, |any, ((a, b), c)| {
                    any | ((a == b) & (b == c) & ((*a == b'<') | (*a == b'>') | (*a == b'|')))
                });
            at += BLOCK;
        }
        Self {
            is_ascii: high.is_ascii(),
            may_end_in_blanks: blank || matches!(bytes.last(), Some(b' ' | b'\t' | b'\r')),
            may_hold_markers: marker,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glance_sees_every_byte_and_every_pair() {
        for size in [0, 1, 2, 3, BLOCK - 1, BLOCK, BLOCK + 1, 2 * BLOCK + 3] {
            let plain = "a".repeat(size);
            let glance = Glance::of(&plain);
            assert!(glance.is_ascii && !glance.may_end_in_blanks && !glance.may_hold_markers);
            for at in (0..size).filter(|at| at % 509 < 4 || at + 9 > size || at % BLOCK > BLOCK - 9)
            {
                for (part, wanted) in [
                    ("\u{e4}", (false, false, false)),
                    (" \n", (true, true, false)),
                    ("\t\n", (true, true, false)),
                    ("\r\n", (true, true, false)),
                    ("\n ", (true, at + 1 == size, false)),
                    ("<<<", (true, false, true)),
                    (">>>", (true, false, true)),
                    ("|||", (true, false, true)),
                    ("<<>", (true, false, false)),
                ] {
                    let text = format!("{}{part}{}", "a".repeat(at), "a".repeat(size - at - 1));
                    let glance = Glance::of(&text);
                    let seen = (
                        glance.is_ascii,
                        glance.may_end_in_blanks,
                        glance.may_hold_markers,
                    );
                    assert_eq!(seen, wanted, "{part:?} at {at} of {size}");
                }
            }
        }
    }
}
