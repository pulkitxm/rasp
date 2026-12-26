use super::Target;

const PIECES: &[&str] = &[
    "\u{e9}",
    "\u{65e5}\u{672c}",
    "\u{1f469}\u{200d}\u{1f467}",
    "\u{a0}",
    "\u{200b}",
    "\u{2028}",
    "\u{feff}",
    "\u{3000}",
    "\u{ad}",
    "\u{85}",
    "\u{b}",
    "\u{c}",
    "\0",
    "\r",
    "\t",
    "\\",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "<",
    ">",
    "\"",
    "'",
    "`",
    ";",
    ",",
    ":",
    "=",
    "*",
    "#",
    "-",
    "|",
    "&",
    "@",
    "$",
    "/",
    "!",
    "%",
    "~",
    "?",
    ".",
    "+",
    "0",
    "\\\n",
    "\n",
    "\n\n",
    "\n\n\n",
    " ",
    "    ",
];
const SMALL: usize = 1200;
const LONG_WORD: &str = "aVeryLongWordThatDoesNotFitOnTheLineWithTheOtherWordsAroundItAtAll";

#[derive(Debug, Clone)]
pub(super) struct Random(u64);

impl Random {
    pub(super) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    pub(super) fn below(&mut self, limit: usize) -> usize {
        let limit = u64::try_from(limit.max(1)).unwrap_or(1);
        usize::try_from(self.next() % limit).unwrap_or(0)
    }

    fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.below(items.len())]
    }
}

pub(super) fn tokens(text: &str) -> Vec<&str> {
    let kind = |c: char| (c.is_alphanumeric() || c == '_', c.is_whitespace());
    let mut tokens = Vec::new();
    let mut start = 0;
    let mut previous = None;
    for (at, c) in text.char_indices() {
        let current = kind(c);
        if previous.is_some_and(|before| before != current || current == (false, false)) {
            tokens.push(&text[start..at]);
            start = at;
        }
        previous = Some(current);
    }
    if start < text.len() {
        tokens.push(&text[start..]);
    }
    tokens
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn window<'a>(text: &'a str, random: &mut Random, longest: usize) -> &'a str {
    let lines = lines(text);
    let start = random.below(lines.len());
    let end = lines.len().min(start + 1 + random.below(longest));
    let from: usize = lines[..start].iter().map(|line| line.len()).sum();
    let length: usize = lines[start..end].iter().map(|line| line.len()).sum();
    &text[from..from + length]
}

pub(super) fn case(
    target: &Target,
    seeds: &[&str],
    pool: &[String],
    careful: bool,
    random: &mut Random,
) -> String {
    let reuse = !pool.is_empty() && random.below(5) < 3;
    let seed = if reuse {
        pool[random.below(pool.len())].as_str()
    } else {
        random.pick(seeds)
    };
    let mut text = match random.below(8) {
        _ if reuse || careful && seed.len() < SMALL => seed.to_owned(),
        0 | 1 => seed.to_owned(),
        2 | 3 => window(seed, random, 40).to_owned(),
        _ => window(seed, random, 8).to_owned(),
    };
    let gentle = random.below(if careful { 5 } else { 2 }) != 1;
    for _ in 0..random.below(4) {
        text = change(target, &text, seeds, gentle, random);
    }
    if takes_ignore_comments(target.name) && random.below(8) == 0 {
        text = with_ignored_line(target, &text, random);
    }
    if random.below(12) == 0 {
        text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    if random.below(12) == 0 {
        text.truncate(text.trim_end().len());
    }
    text
}

fn takes_ignore_comments(name: &str) -> bool {
    [
        "yaml", "markdown", "mdx", "graphql", "toml", "jsonc", "json5",
    ]
    .contains(&name)
}

fn with_ignored_line(target: &Target, text: &str, random: &mut Random) -> String {
    let mut lines = lines(text);
    let place = random.below(lines.len() + 1);
    let next = lines.get(place).copied().unwrap_or_default();
    let indent = &next[..next.len() - next.trim_start_matches([' ', '\t', '-', '>']).len()];
    let indent = if random.below(4) == 0 {
        indent.to_owned()
    } else {
        indent.replace('-', " ")
    };
    let (open, close) = target.comments[random.below(target.comments.len())];
    let words = random.pick(&[
        "prettier-ignore",
        "prettier-ignore",
        "oxfmt-ignore",
        "prettier-ignore-start",
        "prettier-ignore-end",
        "fmt: off",
        "fmt: skip",
        "fmt: on",
    ]);
    let line = format!("{indent}{open} {words} {}\n", close.trim_end());
    lines.insert(place, &line);
    lines.concat()
}

fn change(
    target: &Target,
    text: &str,
    seeds: &[&str],
    gentle: bool,
    random: &mut Random,
) -> String {
    let mut parts = tokens(text);
    let place = random.below(parts.len() + 1);
    let marker = random.below(9000) + 1000;
    let owned;
    let kind = if gentle {
        [0, 4, 4, 12][random.below(4)]
    } else {
        random.below(16)
    };
    match kind {
        0 | 1 => {
            let (open, close) = target.comments[random.below(target.comments.len())];
            owned = format!("{open}k{marker}k{close}");
            parts.insert(place, &owned);
        }
        2 | 3 => parts.insert(place, random.pick(PIECES)),
        4 | 5 => space(&mut parts, random),
        6 if place < parts.len() => _ = parts.remove(place),
        7 if place < parts.len() => {
            let other = random.below(parts.len());
            parts.swap(place, other);
        }
        8 => {
            let donor = tokens(random.pick(seeds));
            let from = random.below(donor.len());
            let to = donor.len().min(from + 1 + random.below(12));
            let end = parts.len().min(place + random.below(4));
            drop(parts.splice(place..end, donor[from..to].iter().copied()));
        }
        10 => parts.truncate(place),
        11 => {
            let depth = 1 + random.below(6);
            let end = place + random.below(parts.len() - place + 1);
            let inner = parts[place..end].concat();
            owned = format!(
                "{}{inner}{}",
                target.nest.0.repeat(depth),
                target.nest.1.repeat(depth)
            );
            drop(parts.splice(place..end, [owned.as_str()]));
        }
        12 => {
            let words: Vec<usize> = (0..parts.len())
                .filter(|&at| parts[at].starts_with(char::is_alphanumeric))
                .collect();
            if !words.is_empty() {
                let at = words[random.below(words.len())];
                parts[at] = random.pick(&[LONG_WORD, "a", "x1", "0", "\u{65e5}\u{672c}"]);
            }
        }
        13 => {
            let end = parts.len().min(place + 1 + random.below(12));
            let copy: Vec<&str> = parts[place..end].to_vec();
            let to = random.below(parts.len() + 1);
            drop(parts.splice(to..to, copy));
        }
        _ => return line_change(text, seeds, random),
    }
    parts.concat()
}

fn space(parts: &mut Vec<&str>, random: &mut Random) {
    let blanks: Vec<usize> = (0..parts.len())
        .filter(|&at| parts[at].trim().is_empty())
        .collect();
    let blank = random.pick(&["", " ", "  ", "\n", "\n\n\n", "\t", "\n  ", " \n", "\n    "]);
    if blanks.is_empty() || random.below(3) == 0 {
        parts.insert(random.below(parts.len() + 1), blank);
    } else {
        parts[blanks[random.below(blanks.len())]] = blank;
    }
}

fn line_change(text: &str, seeds: &[&str], random: &mut Random) -> String {
    let mut lines = lines(text);
    let place = random.below(lines.len() + 1);
    let owned;
    match random.below(6) {
        0 if place < lines.len() => _ = lines.remove(place),
        1 if place < lines.len() => lines.insert(random.below(lines.len()), lines[place]),
        2 if place < lines.len() => {
            owned = format!(
                "{}{}",
                random.pick(&[" ", "  ", "    ", "\t"]),
                lines[place]
            );
            lines[place] = &owned;
        }
        3 if place < lines.len() => {
            let line = lines[place];
            let cut = line.trim_start_matches([' ', '\t']);
            lines[place] = random.pick(&[cut, line.strip_prefix(' ').unwrap_or(line)]);
        }
        _ => lines.insert(place, window(random.pick(seeds), random, 6)),
    }
    lines.concat()
}

pub(super) fn smallest(text: &str, mut fails: impl FnMut(&str) -> bool) -> String {
    let mut best = text.to_owned();
    let splits: [fn(&str) -> Vec<&str>; 3] = [lines, tokens, |text| {
        text.split_inclusive(|_: char| true).collect()
    }];
    loop {
        let before = best.len();
        for split in splits {
            let mut size = split(&best).len();
            while size > 0 {
                let mut start = 0;
                while start < split(&best).len() {
                    let mut parts = split(&best);
                    let end = parts.len().min(start + size);
                    parts.drain(start..end).for_each(drop);
                    let shorter = parts.concat();
                    if fails(&shorter) {
                        best = shorter;
                    } else {
                        start = end;
                    }
                }
                size >>= 1;
            }
        }
        if best.len() == before {
            return best;
        }
    }
}
