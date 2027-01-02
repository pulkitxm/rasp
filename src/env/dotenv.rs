#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) value: String,
    pub(crate) line: usize,
    pub(crate) is_literal: bool,
    pub(crate) plain_dollars: Vec<usize>,
    pub(crate) comments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParseError {
    pub(crate) line: usize,
    pub(crate) message: String,
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}

fn unescape(raw: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(raw.len());
    let mut dollars = Vec::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some(other) => {
                if other == '$' {
                    dollars.push(out.len());
                }
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    (out, dollars)
}

fn with_plain_dollars(raw: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(raw.len());
    let mut dollars = Vec::new();
    let mut at = 0;
    for (slash, _) in raw.match_indices("\\$") {
        let named = raw.get(slash + 2..).and_then(|rest| rest.chars().next());
        if !named.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '_' | '{')) {
            continue;
        }
        out.push_str(raw.get(at..slash).unwrap_or_default());
        dollars.push(out.len());
        at = slash + 1;
    }
    out.push_str(raw.get(at..).unwrap_or_default());
    (out, dollars)
}

fn closing(text: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' && quote == '"' {
            escaped = true;
            continue;
        }
        if c == quote {
            return Some(at);
        }
    }
    None
}

enum Quoted {
    No,
    Closed((String, Vec<usize>), usize),
    Open(String),
}

fn quoted(rest: &str, following: &[&str]) -> Quoted {
    let Some(quote @ ('"' | '\'' | '`')) = rest.chars().next() else {
        return Quoted::No;
    };
    let first = rest.get(1..).unwrap_or_default();
    let mut body = first.to_owned();
    let mut more = 0;
    let end = loop {
        if let Some(end) = closing(&body, quote) {
            break Some(end);
        }
        let Some(next) = following.get(more) else {
            break None;
        };
        body.push('\n');
        body.push_str(next);
        more += 1;
    };
    let ends_well = end.is_some_and(|end| {
        let tail = body.get(end + 1..).unwrap_or_default().trim_start();
        tail.is_empty() || tail.starts_with('#')
    });
    match end {
        Some(end) if ends_well => {
            let inner = body.get(..end).unwrap_or_default();
            let value = match quote {
                '"' => unescape(inner),
                '`' => with_plain_dollars(inner),
                _ => (inner.to_owned(), Vec::new()),
            };
            Quoted::Closed(value, more)
        }
        Some(_) if more == 0 => Quoted::No,
        _ => Quoted::Open(first.trim().to_owned()),
    }
}

pub(crate) fn parse(text: &str) -> (Vec<Entry>, Vec<ParseError>) {
    let lines: Vec<&str> = text.lines().collect();
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    let mut comments: Vec<String> = Vec::new();
    let mut index = 0;
    while let Some(raw) = lines.get(index) {
        let number = index + 1;
        index += 1;
        let line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            comments.clear();
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            comments.push(comment.trim().to_owned());
            continue;
        }
        let line = line
            .strip_prefix("export")
            .filter(|rest| rest.starts_with(char::is_whitespace))
            .map_or(line, str::trim_start);
        let after_colon = line
            .split_once(':')
            .filter(|(key, _)| !key.trim_end().contains([' ', '=']));
        let Some((key, rest)) = after_colon
            .filter(|(_, rest)| rest.starts_with(char::is_whitespace))
            .or_else(|| line.split_once('='))
            .or(after_colon)
        else {
            errors.push(ParseError {
                line: number,
                message: "expected KEY=VALUE".to_owned(),
            });
            comments.clear();
            continue;
        };
        let key = key.trim();
        if !valid_key(key) {
            errors.push(ParseError {
                line: number,
                message: "invalid variable name; use letters, digits and underscores".to_owned(),
            });
            comments.clear();
            continue;
        }
        let is_spaced = rest.starts_with(char::is_whitespace);
        let rest = rest.trim_start();
        let ((value, plain_dollars), end) =
            match quoted(rest, lines.get(index..).unwrap_or_default()) {
                Quoted::Closed(value, more) => (value, index + more),
                Quoted::Open(value) => {
                    errors.push(ParseError {
                        line: number,
                        message: "quoted value is never closed".to_owned(),
                    });
                    ((value, Vec::new()), index)
                }
                Quoted::No => {
                    let is_comment = |at: &usize| {
                        let before = rest.get(..*at).unwrap_or_default();
                        before.ends_with([' ', '\t']) || *at == 0 && is_spaced
                    };
                    let cut = rest.match_indices('#').map(|(at, _)| at).find(is_comment);
                    let cut = cut.unwrap_or(rest.len());
                    let value = rest.get(..cut).unwrap_or(rest).trim();
                    (with_plain_dollars(value), index)
                }
            };
        index = end;
        entries.push(Entry {
            key: key.to_owned(),
            value,
            line: number,
            is_literal: rest.starts_with('\''),
            plain_dollars,
            comments: std::mem::take(&mut comments),
        });
    }
    (entries, errors)
}

pub(crate) fn is_placeholder(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.is_empty()
        || (lower.starts_with('<') && lower.ends_with('>'))
        || (lower.starts_with("${") && lower.ends_with('}'))
        || lower
            .chars()
            .all(|c| c == 'x' || c == '*' || c == '.' || c == '-' || c == '_')
        || [
            "changeme",
            "change-me",
            "change_me",
            "your",
            "example",
            "placeholder",
            "replace",
            "secret",
            "todo",
            "xxx",
            "...",
        ]
        .iter()
        .any(|word| lower.contains(word))
}

#[cfg(test)]
mod tests {
    use super::{is_placeholder, parse};

    #[test]
    fn parses_quotes_exports_comments_and_multiline() {
        let text = "# @type=int\nexport PORT=3000 # trailing\nNAME='a # b'\nMULTI=\"one\ntwo\\tx\"\n\nBAD LINE\nEMPTY=\n";
        let (entries, errors) = parse(text);
        let pairs: Vec<(&str, &str, usize)> = entries
            .iter()
            .map(|e| (e.key.as_str(), e.value.as_str(), e.line))
            .collect();
        assert_eq!(
            pairs,
            [
                ("PORT", "3000", 2),
                ("NAME", "a # b", 3),
                ("MULTI", "one\ntwo\tx", 4),
                ("EMPTY", "", 8)
            ],
            "entries"
        );
        assert_eq!(
            entries.first().map(|e| e.comments.clone()),
            Some(vec!["@type=int".to_owned()]),
            "comments"
        );
        assert_eq!(errors.len(), 1, "one bad line");
        assert_eq!(errors.first().map(|e| e.line), Some(7), "bad line number");
    }

    #[test]
    fn spots_placeholders() {
        assert!(is_placeholder("<your-token>"), "angle");
        assert!(is_placeholder("changeme"), "word");
        assert!(is_placeholder("xxxx"), "x");
        assert!(!is_placeholder("sk_live_4f9a8b7c"), "real looking");
    }
}
