use std::ops::Range;

const LONG_ENOUGH: usize = 6;
const LEAST_START: usize = 4;
const LONGEST_UNIT: usize = 12;
const CUT: &str = "…";
const NAMED: [(&str, u8); 32] = [
    ("amp", b'&'),
    ("lt", b'<'),
    ("gt", b'>'),
    ("quot", b'"'),
    ("apos", b'\''),
    ("sol", b'/'),
    ("bsol", b'\\'),
    ("plus", b'+'),
    ("equals", b'='),
    ("period", b'.'),
    ("comma", b','),
    ("colon", b':'),
    ("semi", b';'),
    ("excl", b'!'),
    ("quest", b'?'),
    ("num", b'#'),
    ("percnt", b'%'),
    ("dollar", b'$'),
    ("ast", b'*'),
    ("midast", b'*'),
    ("lpar", b'('),
    ("rpar", b')'),
    ("lsqb", b'['),
    ("rsqb", b']'),
    ("lcub", b'{'),
    ("rcub", b'}'),
    ("lowbar", b'_'),
    ("grave", b'`'),
    ("commat", b'@'),
    ("verbar", b'|'),
    ("vert", b'|'),
    ("Hat", b'^'),
];

fn hex(text: &[u8], at: usize, digits: usize) -> Option<u32> {
    let digits = text.get(at..at + digits)?;
    digits.iter().try_fold(0, |sum, byte| {
        Some(sum * 16 + char::from(*byte).to_digit(16)?)
    })
}

fn percents(text: &[u8], at: usize, wanted: u8, ends: &mut Vec<usize>) {
    let mut at = at + 1;
    while let Some(byte) = hex(text, at, 2) {
        if byte == u32::from(wanted) {
            ends.push(at + 2);
        }
        if text.get(at..at + 2) != Some(b"25") {
            break;
        }
        at += 2;
    }
}

fn entities(text: &[u8], at: usize, wanted: u8, ends: &mut Vec<usize>) {
    let mut at = at + 1;
    while text.get(at..).is_some_and(|rest| rest.starts_with(b"amp;")) {
        at += 4;
        if wanted == b'&' {
            ends.push(at);
        }
    }
    let rest = text.get(at..).unwrap_or_default();
    let mut close = |length: usize| {
        let semicolon = rest.get(length) == Some(&b';');
        ends.push(at + length + usize::from(semicolon));
    };
    if let [b'#', number @ ..] = rest {
        let radix = if matches!(number, [b'x' | b'X', ..]) {
            16
        } else {
            10
        };
        let start = usize::from(radix == 16);
        let mut value = 0_u32;
        for (count, digit) in number
            .iter()
            .skip(start)
            .map_while(|byte| char::from(*byte).to_digit(radix))
            .enumerate()
        {
            value = value.saturating_mul(radix).saturating_add(digit);
            if value == u32::from(wanted) {
                close(2 + start + count);
            }
        }
        return;
    }
    NAMED
        .iter()
        .filter(|(name, byte)| *byte == wanted && rest.starts_with(name.as_bytes()))
        .for_each(|(name, _)| close(name.len()));
}

fn escapes(text: &[u8], at: usize, wanted: u8, ends: &mut Vec<usize>) {
    let slashes = text
        .iter()
        .skip(at)
        .take_while(|byte| **byte == b'\\')
        .count();
    if wanted == b'\\' {
        ends.extend((2..=slashes).map(|count| at + count));
    }
    escaped(text, at + slashes, wanted, ends);
}

fn escaped(text: &[u8], at: usize, wanted: u8, ends: &mut Vec<usize>) {
    match text.get(at) {
        Some(byte) if *byte == wanted => ends.push(at + 1),
        Some(b'u') if hex(text, at + 1, 4) == Some(u32::from(wanted)) => ends.push(at + 5),
        Some(b'x') if hex(text, at + 1, 2) == Some(u32::from(wanted)) => ends.push(at + 3),
        _ => {}
    }
}

fn written(text: &[u8], at: usize, wanted: u8, ends: &mut Vec<usize>) {
    match text.get(at) {
        Some(byte) if *byte == wanted => ends.push(at + 1),
        Some(b'+') if wanted == b' ' => ends.push(at + 1),
        _ => {}
    }
    match text.get(at) {
        Some(b'&') => entities(text, at, wanted, ends),
        Some(b'\\') => escapes(text, at, wanted, ends),
        Some(b'%') => {
            percents(text, at, wanted, ends);
            let mut slash = Vec::new();
            percents(text, at, b'\\', &mut slash);
            for at in slash {
                if text.get(at) == Some(&b'%') {
                    percents(text, at, wanted, ends);
                }
                escaped(text, at, wanted, ends);
            }
        }
        _ => {}
    }
}

fn cut_at(text: &[u8], at: usize) -> Option<usize> {
    let rest = text.get(at..)?;
    let started = matches!(rest, [b'%' | b'&' | b'\\', ..]);
    let unit = rest
        .iter()
        .take(LONGEST_UNIT)
        .take_while(|byte| {
            started
                && (byte.is_ascii_alphanumeric()
                    || matches!(byte, b'%' | b'&' | b'\\' | b'#' | b';'))
        })
        .count();
    rest.get(unit..)?
        .starts_with(CUT.as_bytes())
        .then_some(at + unit)
}

#[derive(Clone)]
pub(crate) struct Secret(pub(crate) String);

impl Secret {
    fn found(&self, text: &str, start: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        let long = self.0.len() >= LONG_ENOUGH;
        let mut ends = vec![start];
        for (count, wanted) in self.0.bytes().enumerate() {
            let mut next = Vec::new();
            for at in &ends {
                written(bytes, *at, wanted, &mut next);
            }
            if next.is_empty() {
                return ends
                    .into_iter()
                    .filter(|_| long && count >= LEAST_START)
                    .find_map(|at| cut_at(bytes, at));
            }
            next.sort_unstable();
            next.dedup();
            ends = next;
        }
        let end = ends.pop()?;
        (long || self.stands_alone(text, start..end)).then_some(end)
    }

    fn stands_alone(&self, text: &str, at: Range<usize>) -> bool {
        let number = self.0.bytes().all(|byte| byte.is_ascii_digit());
        let joined = |c: char| c.is_alphanumeric() || (number && c == '.');
        let before = text
            .get(..at.start)
            .and_then(|text| text.chars().next_back());
        let after = text.get(at.end..).and_then(|text| text.chars().next());
        !before.is_some_and(joined) && !after.is_some_and(joined)
    }

    pub(crate) fn hide(&self, text: &str) -> String {
        let first = self.0.bytes().next();
        let mut out = String::with_capacity(text.len());
        let (mut at, mut copied) = (0, 0);
        while let Some(byte) = text.as_bytes().get(at) {
            let candidate = Some(*byte) == first || matches!(byte, b'%' | b'&' | b'\\' | b'+');
            if let Some(end) = candidate.then(|| self.found(text, at)).flatten() {
                out.push_str(text.get(copied..at).unwrap_or_default());
                out.push_str("***");
                (at, copied) = (end, end);
            } else {
                at += 1;
            }
        }
        out.push_str(text.get(copied..).unwrap_or_default());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Secret;

    fn hidden(secret: &str, text: &str) -> String {
        Secret(secret.to_owned()).hide(text)
    }

    #[test]
    fn a_value_is_hidden_however_a_page_writes_it() {
        for written in [
            "mF3k/Tb+8.X==&'z",
            "mF3k%2FTb%2B8.X%3D%3D%26'z",
            "mF3k%2fTb%2b8%2eX%3d%3d%26%27z",
            "%6D%46%33%6B%2F%54%62%2B%38%2E%58%3D%3D%26%27%7A",
            "mF3k%252FTb%252B8.X%253D%253D%2526%2527z",
            r"mF3k\/Tb+8.X==\u0026\u0027z",
            r"mF3k\x2fTb\x2b8.X==\x26\'z",
            r"mF3k\\/Tb+8.X==&\\'z",
            "mF3k&sol;Tb&plus;8&period;X&equals;&equals;&amp;&apos;z",
            "mF3k&#47Tb&#x2B;8.X==&amp;amp;&#39;z",
            "mF3k%5C%2FTb+8.X==&'z",
            "mF3k%5C/Tb%5Cx2b8.X==&'z",
            "mF3k/Tb&#438.X==&'z",
        ] {
            let text = format!("<a href=\"/x?k={written}\">é");
            let shown = hidden("mF3k/Tb+8.X==&'z", &text);
            assert_eq!(shown, "<a href=\"/x?k=***\">é", "{written}");
        }
        assert_eq!(hidden("a%2Fb c%", "a%2Fb c% a%252Fb+c%25"), "*** ***");
    }

    #[test]
    fn the_start_of_a_value_is_hidden_where_the_text_is_cut() {
        for written in [
            "mF3k/Tb+8v…",
            "mF3k%2FTb%2B…",
            "mF3k%2FTb%2…",
            "%6D%46%33%6B%…",
            "mF3k&sol;Tb&pl…",
            "mF3k…",
        ] {
            assert_eq!(
                hidden("mF3k/Tb+8vLwXr", &format!("k={written} b")),
                "k=***… b"
            );
        }
        for harmless in ["mF3…", "mF3k/ and more…", "100%…"] {
            assert_eq!(hidden("mF3k/Tb+8vLwXr", harmless), harmless);
        }
    }

    #[test]
    fn a_short_value_is_only_hidden_where_it_stands_alone() {
        let text = "/login?token=1 on 127.0.0.1:9101, contrast 1.16, 12.0pt (16px)";
        assert_eq!(
            hidden("1", text),
            "/login?token=*** on 127.0.0.1:9101, contrast 1.16, 12.0pt (16px)"
        );
        assert_eq!(
            hidden("hunt2", "/none/hunt2.xml is hunt2."),
            "/none/***.xml is ***."
        );
        assert_eq!(hidden("hunt2", "hunt25 hunt…"), "hunt25 hunt…");
    }
}
