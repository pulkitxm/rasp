use fancy_regex::Regex;

const SPACE: &str = " \\t\\n\\x0B\\f\\r";
const WORD: &str = "0-9A-Za-z_";
const LINE_END: &str = "\\n\\r\\u{85}\\u{2028}\\u{2029}";

#[derive(Debug, Clone, Default)]
pub struct Pattern(Option<(Regex, Regex)>);

impl Pattern {
    pub fn new(java: &str) -> Option<Self> {
        Self::with(java, "")
    }

    pub fn with(java: &str, flags: &str) -> Option<Self> {
        let text = translate(java, flags.contains('s'), flags.contains('m'))?;
        let text = if flags.is_empty() {
            text
        } else {
            format!("(?{flags}){text}")
        };
        let whole = Regex::new(&format!("\\A(?:{text})\\z")).ok()?;
        Some(Self(Some((Regex::new(&text).ok()?, whole))))
    }

    pub fn finds(&self, text: &str) -> bool {
        self.find(text, 0).is_some()
    }

    pub fn find(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        let found = self.0.as_ref()?.0.find_from_pos(text, from).ok()??;
        Some((found.start(), found.end()))
    }

    pub fn is_match(&self, text: &str) -> bool {
        let whole = self.0.as_ref().map(|(_, whole)| whole.is_match(text));
        matches!(whole, Some(Ok(true)))
    }

    pub fn groups<'t>(&self, text: &'t str) -> Option<Vec<Option<&'t str>>> {
        let captures = self.0.as_ref()?.0.captures(text).ok()??;
        let groups = captures.iter().map(|group| Some(group?.as_str()));
        Some(groups.collect())
    }

    pub fn group(&self, text: &str, group: usize) -> Option<(usize, usize)> {
        let captures = self.0.as_ref()?.0.captures(text).ok()??;
        captures
            .get(group)
            .map(|found| (found.start(), found.end()))
    }
}

fn translate(java: &str, is_dot_all: bool, is_multiline: bool) -> Option<String> {
    let is_dot_all = is_dot_all || java.contains("(?s");
    let is_multiline = is_multiline || java.contains("(?m");
    let mut out = String::new();
    let mut depth = 0_usize;
    let mut chars = java.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => escape(chars.next()?, &mut chars, depth > 0, &mut out)?,
            '[' => {
                depth += 1;
                out.push('[');
                if chars.next_if_eq(&'^').is_some() {
                    out.push('^');
                }
                if chars.next_if_eq(&']').is_some() {
                    out.push_str("\\]");
                }
            }
            ']' if depth > 0 => {
                depth -= 1;
                out.push(']');
            }
            '~' | '-' if depth > 0 && chars.peek() == Some(&c) => {
                out.push('\\');
                out.push(c);
            }
            '.' if depth == 0 && !is_dot_all => out.push_str(&format!("[^{LINE_END}]")),
            '$' if depth == 0 && !is_multiline => {
                out.push_str(&format!("(?=(?:\\r\\n|[{LINE_END}])?\\z)"));
            }
            '{' if depth == 0 && !is_count(chars.clone()) => return None,
            '*' | '+' | '?' | '}' if depth == 0 && chars.peek() == Some(&'+') => return None,
            _ => out.push(c),
        }
    }
    (depth == 0).then_some(out)
}

fn is_count(chars: impl Iterator<Item = char>) -> bool {
    let count: String = chars.take_while(|c| *c != '}').collect();
    count.starts_with(|c: char| c.is_ascii_digit())
        && count.chars().all(|c| c.is_ascii_digit() || c == ',')
}

fn escape(
    c: char,
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    is_inside: bool,
    out: &mut String,
) -> Option<()> {
    let (set, is_negated) = match c {
        's' => (SPACE, false),
        'S' => (SPACE, true),
        'w' => (WORD, false),
        'W' => (WORD, true),
        'd' => ("0-9", false),
        'D' => ("0-9", true),
        'b' if !is_inside => {
            out.push_str("(?-u:\\b)");
            return Some(());
        }
        't' | 'n' | 'r' | 'f' | 'A' | 'z' | '1'..='9' => {
            out.push('\\');
            out.push(c);
            return Some(());
        }
        'u' => {
            let digits: String = chars.by_ref().take(4).collect();
            let c = char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?;
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
            return Some(());
        }
        'p' | 'P' => {
            let name: String = chars.by_ref().take_while(|c| *c != '}').skip(1).collect();
            let set = match name.as_str() {
                "Upper" | "javaUpperCase" => "A-Z",
                "Lower" | "javaLowerCase" => "a-z",
                "Alpha" => "A-Za-z",
                "Digit" => "0-9",
                "Alnum" => "0-9A-Za-z",
                "Space" => SPACE,
                "Lu" | "Ll" | "L" | "N" | "Nd" => {
                    out.push_str(&format!("\\{c}{{{name}}}"));
                    return Some(());
                }
                _ => return None,
            };
            if name.starts_with("java") {
                return None;
            }
            (set, c == 'P')
        }
        _ if c.is_ascii_alphanumeric() => return None,
        _ => {
            if c.is_ascii_punctuation() && c != '<' && c != '>' {
                out.push('\\');
            }
            out.push(c);
            return Some(());
        }
    };
    match (is_inside, is_negated) {
        (true, false) => out.push_str(set),
        (false, false) => out.push_str(&format!("[{set}]")),
        (_, true) => out.push_str(&format!("[^{set}]")),
    }
    Some(())
}
