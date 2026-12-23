use super::translate::{Translator, literal};

pub(super) const WORD: &str = "0-9A-Za-z_";
pub(super) const BREAKS: &str = "\\x{85}\\x{2028}\\x{2029}";
pub(super) const LINE_ENDS: &str = "\\n\\r\\x{85}\\x{2028}\\x{2029}";

const SPACE: &str = "\\x{20}\\t\\n\\x{b}\\x{c}\\r";
const WIDE: &str =
    "\\x{20}\\t\\x{a0}\\x{1680}\\x{180e}\\x{2000}-\\x{200a}\\x{202f}\\x{205f}\\x{3000}";
const TALL: &str = "\\n\\x{b}\\x{c}\\r\\x{85}\\x{2028}\\x{2029}";

const SCRIPTS: [&str; 12] = [
    "Arabic",
    "Armenian",
    "Bengali",
    "Cyrillic",
    "Devanagari",
    "Greek",
    "Han",
    "Hangul",
    "Hebrew",
    "Hiragana",
    "Katakana",
    "Latin",
];

pub(super) enum Item {
    Char(char),
    Set(String),
}

fn negated(set: &str) -> Item {
    Item::Set(format!("[^{set}]"))
}

fn set(text: &str) -> Item {
    Item::Set(text.to_owned())
}

#[expect(
    clippy::format_push_string,
    reason = "writing into a String would mean discarding a Result"
)]
#[expect(clippy::type_complexity, reason = "the type is used once")]
fn range(first: char, last: char, ignores_case: bool) -> String {
    let code = |c: char| format!("\\x{{{:x}}}", u32::from(c));
    let mut text = format!("{}-{}", code(first), code(last));
    if !ignores_case {
        return text;
    }
    let cases: [(char, char, fn(&char) -> char); 2] = [
        ('a', 'z', char::to_ascii_uppercase),
        ('A', 'Z', char::to_ascii_lowercase),
    ];
    for (low, high, to_other) in cases {
        let (low, high) = (first.max(low), last.min(high));
        if low <= high {
            text.push_str(&format!("{}-{}", to_other(&low), to_other(&high)));
        }
    }
    text
}

fn posix(name: &str) -> Option<&'static str> {
    Some(match name {
        "Lower" => "a-z",
        "Upper" => "A-Z",
        "ASCII" => "\\x{0}-\\x{7f}",
        "Alpha" => "A-Za-z",
        "Digit" => "0-9",
        "Alnum" => "0-9A-Za-z",
        "Punct" => "\\x{21}-\\x{2f}\\x{3a}-\\x{40}\\x{5b}-\\x{60}\\x{7b}-\\x{7e}",
        "Graph" => "\\x{21}-\\x{7e}",
        "Print" => "\\x{20}-\\x{7e}",
        "Blank" => "\\x{20}\\t",
        "Cntrl" => "\\x{0}-\\x{1f}\\x{7f}",
        "XDigit" => "0-9A-Fa-f",
        "Space" => SPACE,
        "javaLowerCase" => "\\p{Lowercase}",
        "javaUpperCase" => "\\p{Uppercase}",
        "javaLetter" => "\\p{L}",
        "javaDigit" => "\\p{Nd}",
        "javaLetterOrDigit" => "\\p{L}\\p{Nd}",
        _ => return None,
    })
}

fn property(name: &str) -> Option<String> {
    if let Some(known) = posix(name) {
        return Some(known.to_owned());
    }
    let short = name.strip_prefix("Is").unwrap_or(name);
    let is_category = matches!(
        short,
        "L" | "Lu"
            | "Ll"
            | "Lt"
            | "Lm"
            | "Lo"
            | "M"
            | "Mn"
            | "Mc"
            | "Me"
            | "N"
            | "Nd"
            | "Nl"
            | "No"
            | "P"
            | "Pc"
            | "Pd"
            | "Ps"
            | "Pe"
            | "Pi"
            | "Pf"
            | "Po"
            | "S"
            | "Sm"
            | "Sc"
            | "Sk"
            | "So"
            | "Z"
            | "Zs"
            | "Zl"
            | "Zp"
    );
    if is_category {
        return Some(format!("\\p{{{short}}}"));
    }
    let short = name.strip_prefix("Is")?;
    if SCRIPTS.contains(&short) {
        return Some(format!("\\p{{Script={short}}}"));
    }
    let known = match short {
        "Alphabetic" => "\\p{Alphabetic}",
        "Letter" => "\\p{L}",
        "Uppercase" => "\\p{Uppercase}",
        "Lowercase" => "\\p{Lowercase}",
        "Digit" => "\\p{Nd}",
        "Punctuation" => "\\p{P}",
        _ => return None,
    };
    Some(known.to_owned())
}

impl Translator {
    pub(super) fn class(&mut self) -> Option<String> {
        let open = if self.eat('^') { "[^" } else { "[" };
        let mut parts = String::new();
        loop {
            match self.peek() {
                Some(']') if !parts.is_empty() => {
                    self.at_next();
                    return Some(format!("{open}{parts}]"));
                }
                Some('[') => {
                    self.at_next();
                    parts.push_str(&self.class()?);
                }
                Some('&') if self.peek_at(1) == Some('&') => {
                    self.at_next();
                    self.at_next();
                    let right = self.right_side()?;
                    if parts.is_empty() || !self.eat(']') {
                        return None;
                    }
                    return Some(format!("{open}[{parts}]&&{right}]"));
                }
                _ => parts.push_str(&self.item()?),
            }
        }
    }

    fn at_next(&mut self) {
        _ = self.bump();
    }

    fn right_side(&mut self) -> Option<String> {
        if self.eat('[') {
            return self.class();
        }
        let mut parts = String::new();
        while self.peek() != Some(']') {
            if matches!(self.peek(), Some('[' | '&' | '^')) {
                return None;
            }
            parts.push_str(&self.item()?);
        }
        (!parts.is_empty()).then(|| format!("[{parts}]"))
    }

    fn item(&mut self) -> Option<String> {
        let first = match self.member()? {
            Item::Set(set) => return Some(set),
            Item::Char(c) => c,
        };
        let is_range = self.peek() == Some('-') && !matches!(self.peek_at(1), Some('[' | ']'));
        if !is_range {
            return Some(literal(first, self.flags.ignores_case));
        }
        self.at_next();
        match self.member()? {
            Item::Char(last) if first <= last => Some(range(first, last, self.flags.ignores_case)),
            _ => None,
        }
    }

    fn member(&mut self) -> Option<Item> {
        match self.bump()? {
            ('\\', false) => self.escaped(),
            (c, _) => Some(Item::Char(c)),
        }
    }

    pub(super) fn escaped(&mut self) -> Option<Item> {
        let (c, is_quoted) = self.bump()?;
        if is_quoted {
            return None;
        }
        Some(match c {
            's' => set(SPACE),
            'S' => negated(SPACE),
            'w' => set(WORD),
            'W' => negated(WORD),
            'd' => set("0-9"),
            'D' => negated("0-9"),
            'h' => set(WIDE),
            'H' => negated(WIDE),
            'v' => set(TALL),
            'V' => negated(TALL),
            'p' | 'P' => return self.property(c == 'P'),
            _ => Item::Char(self.escaped_char(c)?),
        })
    }

    fn escaped_char(&mut self, c: char) -> Option<char> {
        Some(match c {
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            'f' => '\u{c}',
            'a' => '\u{7}',
            'e' => '\u{1b}',
            'x' if self.eat('{') => {
                let mut code = String::new();
                while let Some(digit) = self.peek().filter(char::is_ascii_hexdigit) {
                    code.push(digit);
                    self.at_next();
                }
                let is_closed = self.eat('}');
                return char::from_u32(u32::from_str_radix(&code, 16).ok()?).filter(|_| is_closed);
            }
            'x' => return char::from_u32(self.hex(2)?),
            'u' => return self.unit(),
            'c' => return char::from_u32(u32::from(self.bump()?.0) ^ 64),
            '0' => return self.octal(),
            _ if c.is_ascii_alphanumeric() => return None,
            _ => c,
        })
    }

    fn hex(&mut self, count: usize) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            value = value * 16 + self.bump()?.0.to_digit(16)?;
        }
        Some(value)
    }

    fn unit(&mut self) -> Option<char> {
        let high = self.hex(4)?;
        if !(0xd800..0xdc00).contains(&high) {
            return char::from_u32(high);
        }
        if !self.eat('\\') || !self.eat('u') {
            return None;
        }
        let low = self
            .hex(4)?
            .checked_sub(0xdc00)
            .filter(|low| *low < 0x400)?;
        char::from_u32(0x10000 + ((high - 0xd800) << 10) + low)
    }

    fn octal(&mut self) -> Option<char> {
        let mut value = self.peek()?.to_digit(8)?;
        self.at_next();
        let most = if value <= 3 { 2 } else { 1 };
        for _ in 0..most {
            let Some(digit) = self.peek().and_then(|c| c.to_digit(8)) else {
                break;
            };
            value = value * 8 + digit;
            self.at_next();
        }
        char::from_u32(value)
    }

    fn property(&mut self, is_negated: bool) -> Option<Item> {
        let mut name = String::new();
        let (first, _) = self.bump()?;
        if first == '{' {
            loop {
                match self.bump()?.0 {
                    '}' => break,
                    c => name.push(c),
                }
            }
        } else {
            name.push(first);
        }
        if self.flags.ignores_case {
            return None;
        }
        let known = property(&name)?;
        Some(if is_negated {
            negated(&known)
        } else {
            Item::Set(known)
        })
    }
}
