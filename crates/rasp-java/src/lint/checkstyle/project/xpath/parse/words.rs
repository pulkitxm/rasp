pub(crate) enum Word {
    Name(String),
    Text(String),
    Number(f64),
    Symbol(&'static str),
}

const SYMBOLS: [&str; 19] = [
    "//", "::", "..", "!=", "<=", ">=", "/", ".", "@", "[", "]", "(", ")", "|", ",", "=", "<", ">",
    "*",
];

const fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

pub(crate) fn words(text: &str) -> Option<Vec<Word>> {
    let mut words = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let (word, after) = if first.is_ascii_alphabetic() || first == '_' {
            let (name, after) = rest.split_at(rest.find(|c| !is_name(c)).unwrap_or(rest.len()));
            (Word::Name(name.to_owned()), after)
        } else if first.is_ascii_digit() {
            let is_number = |c: char| c.is_ascii_digit() || c == '.';
            let end = rest.find(|c| !is_number(c)).unwrap_or(rest.len());
            let (number, after) = rest.split_at(end);
            if after.starts_with(is_name) {
                return None;
            }
            (Word::Number(number.parse().ok()?), after)
        } else if matches!(first, '\'' | '"') {
            quoted(rest.strip_prefix(first)?, first)?
        } else {
            let (symbol, after) = SYMBOLS
                .into_iter()
                .find_map(|symbol| Some((symbol, rest.strip_prefix(symbol)?)))?;
            (Word::Symbol(symbol), after)
        };
        words.push(word);
        rest = after.trim_start();
    }
    Some(words)
}

fn quoted(rest: &str, quote: char) -> Option<(Word, &str)> {
    let mut text = String::new();
    let mut rest = rest;
    loop {
        let (inner, after) = rest.split_once(quote)?;
        text.push_str(inner);
        let Some(after) = after.strip_prefix(quote) else {
            return Some((Word::Text(text), after));
        };
        text.push(quote);
        rest = after;
    }
}
