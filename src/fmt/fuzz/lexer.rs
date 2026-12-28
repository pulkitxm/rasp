#[derive(Debug, Clone, Copy)]
pub(super) struct Quote {
    pub(super) open: &'static str,
    pub(super) close: &'static str,
    pub(super) escapes: bool,
    pub(super) lines: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a rule of a language"
)]
#[derive(Debug, Clone, Copy)]
pub(super) struct Syntax {
    pub(super) line_comments: &'static [&'static str],
    pub(super) block_comments: &'static [(&'static str, &'static str)],
    pub(super) nested_comments: bool,
    pub(super) quotes: &'static [Quote],
    pub(super) lifetimes: bool,
    pub(super) hashed_quotes: bool,
    pub(super) returns_end_lines: bool,
    pub(super) dollars_in_names: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token {
    Code(String),
    Number(String),
    Text(String),
    Comment(String),
}

pub(super) fn lex(text: &str, syntax: &Syntax) -> Option<Vec<Token>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let rest = &text[at..];
        let length = if first.is_whitespace() || first == '\u{feff}' {
            at += first.len_utf8();
            continue;
        } else if syntax
            .line_comments
            .iter()
            .any(|open| rest.starts_with(open))
        {
            let ends = |c: char| c == '\n' || c == '\r' && syntax.returns_end_lines;
            let length = rest.find(ends).unwrap_or(rest.len());
            found.push(Token::Comment(rest[..length].trim_end().to_owned()));
            length
        } else if let Some((open, close)) = syntax
            .block_comments
            .iter()
            .find(|(open, _)| rest.starts_with(open))
        {
            let length = block(rest, open, close, syntax.nested_comments)?;
            found.push(Token::Comment(rest[..length].to_owned()));
            length
        } else if syntax.hashed_quotes
            && let Some((start, close)) = hashed(rest)
        {
            let length = start + rest[start..].find(&close)? + close.len();
            found.push(Token::Text(rest[..length].to_owned()));
            length
        } else if syntax.lifetimes && is_lifetime(rest) {
            found.push(Token::Code("'".to_owned()));
            1
        } else if let Some(quote) = syntax
            .quotes
            .iter()
            .find(|quote| rest.starts_with(quote.open))
        {
            let length = quoted(rest, quote)?;
            found.push(Token::Text(rest[..length].to_owned()));
            length
        } else if let Some(length) = numeric(rest) {
            found.push(Token::Number(canonical(&rest[..length])));
            length
        } else {
            let length = word(rest, first, syntax.dollars_in_names);
            found.push(Token::Code(rest[..length].to_owned()));
            length
        };
        at += length;
    }
    Some(found)
}

fn word(rest: &str, first: char, dollars: bool) -> usize {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$' && dollars;
    if part(first) {
        rest.find(|c| !part(c)).unwrap_or(rest.len())
    } else {
        first.len_utf8()
    }
}

fn digits(text: &str) -> usize {
    text.find(|c: char| !c.is_ascii_digit() && c != '_')
        .unwrap_or(text.len())
}

pub(super) fn numeric(rest: &str) -> Option<usize> {
    let fraction = |text: &str| {
        text.strip_prefix('.')
            .filter(|after| after.starts_with(|c: char| c.is_ascii_digit()))
            .map_or(0, |after| 1 + digits(after))
    };
    if !rest.starts_with(|c: char| c.is_ascii_digit()) && fraction(rest) == 0 {
        return None;
    }
    let prefix = rest.get(..2).unwrap_or_default().to_ascii_lowercase();
    if matches!(prefix.as_str(), "0x" | "0b" | "0o") {
        let whole = word(rest, '0', false);
        let power = rest[whole..].strip_prefix('.').and_then(|behind| {
            let digits = behind.trim_start_matches(|c: char| c.is_ascii_hexdigit() || c == '_');
            let power = digits.strip_prefix(['p', 'P'])?;
            let power = power.strip_prefix(['+', '-']).unwrap_or(power);
            let end = power.trim_start_matches(|c: char| c.is_ascii_digit());
            (end.len() < power.len()).then_some(rest.len() - end.len())
        });
        return Some(power.unwrap_or(whole));
    }
    let mut length = if rest.starts_with('.') {
        0
    } else {
        digits(rest)
    };
    length += fraction(&rest[length..]);
    let dot = rest[length..].strip_prefix('.');
    if dot.is_some_and(|after| {
        !after.starts_with(|c: char| c.is_alphabetic() || c == '.' || c == '_')
    }) {
        length += 1;
    }
    if let Some(power) = rest[length..].strip_prefix(['e', 'E']) {
        let sign = usize::from(power.starts_with(['+', '-']));
        let size = digits(&power[sign..]);
        if size > 0 && !power[sign..].starts_with('_') {
            length += 1 + sign + size;
        }
    }
    Some(length)
}

pub(super) fn canonical(number: &str) -> String {
    let number = number.replace('_', "").to_ascii_lowercase();
    if number.starts_with("0x") || number.starts_with("0b") || number.starts_with("0o") {
        return number;
    }
    let (body, power) = number.split_once('e').unwrap_or((&number, "0"));
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    let digits = format!("{whole}{fraction}");
    let kept = digits.trim_end_matches('0');
    let short = kept.trim_start_matches('0');
    if short.is_empty() {
        return "0".to_owned();
    }
    let Ok(power) = power.parse::<i64>() else {
        return number;
    };
    let moved = i64::try_from(digits.len() - kept.len()).unwrap_or(0)
        - i64::try_from(fraction.len()).unwrap_or(0);
    match usize::try_from(power + moved) {
        Ok(zeros) if zeros <= 20 => format!("{short}{}", "0".repeat(zeros)),
        _ => format!("{short}e{}", power + moved),
    }
}

fn block(rest: &str, open: &str, close: &str, nested: bool) -> Option<usize> {
    let mut depth = 1;
    let mut at = open.len();
    loop {
        let end = at + rest[at..].find(close)?;
        if nested && let Some(inner) = rest[at..].find(open).filter(|inner| at + inner < end) {
            depth += 1;
            at += inner + open.len();
            continue;
        }
        depth -= 1;
        at = end + close.len();
        if depth == 0 {
            return Some(at);
        }
    }
}

fn quoted(rest: &str, quote: &Quote) -> Option<usize> {
    let mut at = quote.open.len();
    loop {
        let here = &rest[at..];
        if here.starts_with(quote.close) {
            return Some(at + quote.close.len());
        }
        let c = here.chars().next()?;
        if c == '\n' && !quote.lines {
            return None;
        }
        at += c.len_utf8();
        if c == '\\' && quote.escapes {
            at += rest[at..].chars().next()?.len_utf8();
        }
    }
}

fn hashed(rest: &str) -> Option<(usize, String)> {
    let body = rest
        .strip_prefix("br")
        .or_else(|| rest.strip_prefix("cr"))
        .or_else(|| rest.strip_prefix('r'))
        .unwrap_or(rest);
    let after = body.trim_start_matches('#');
    let hashes = &body[..body.len() - after.len()];
    if !after.starts_with('"') || (hashes.is_empty() && body.len() == rest.len()) {
        return None;
    }
    let quotes = if after.starts_with("\"\"\"") { 3 } else { 1 };
    let start = rest.len() - after.len() + quotes;
    Some((start, format!("{}{hashes}", "\"".repeat(quotes))))
}

fn is_lifetime(rest: &str) -> bool {
    let Some(name) = rest.strip_prefix('\'') else {
        return false;
    };
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && chars.next() != Some('\'')
}
