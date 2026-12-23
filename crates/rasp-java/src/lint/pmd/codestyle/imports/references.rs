use std::iter::from_fn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pattern {
    See,
    Link,
    Value,
    Throws,
    Exception,
    Snippet,
    Markdown,
}

const PATTERNS: [(Pattern, &str); 7] = [
    (Pattern::See, "@see"),
    (Pattern::Link, "{@link"),
    (Pattern::Value, "{@value"),
    (Pattern::Throws, "@throws"),
    (Pattern::Exception, "@exception"),
    (Pattern::Snippet, "//"),
    (Pattern::Markdown, "["),
];

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Reference<'t> {
    pub name: Option<&'t str>,
    list: Option<&'t str>,
}

impl<'t> Reference<'t> {
    #[expect(
        clippy::similar_names,
        reason = "the names follow the terms of the grammar"
    )]
    pub(super) fn params(self) -> impl Iterator<Item = &'t str> {
        let list = self.list.unwrap_or_default();
        let mut params: Vec<&str> = list.split(',').collect();
        let last = params.len().saturating_sub(1);
        for (at, param) in params.iter_mut().enumerate() {
            if at > 0 {
                *param = param.trim_start_matches(is_space);
            }
            if at < last {
                *param = param.trim_end_matches(is_space);
            }
        }
        params.into_iter().map(|param| {
            let mut param = param.strip_suffix("...").unwrap_or(param);
            while let Some(shorter) = param.strip_suffix("[]") {
                param = shorter;
            }
            param
        })
    }
}

const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

const fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub(super) fn filtered(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, line) in text.lines().enumerate() {
        if at > 0 {
            out.push('\n');
        }
        let line = trim(line);
        let line = line.strip_suffix("*/").unwrap_or(line);
        let markup = ["/**", "///", "//", "/*", "*"];
        let line = markup
            .iter()
            .find_map(|markup| line.strip_prefix(markup))
            .unwrap_or(line);
        out.push_str(trim(line));
    }
    out
}

fn trim(line: &str) -> &str {
    line.trim_matches(|c| c <= ' ')
}

pub(super) fn all(text: &str) -> impl Iterator<Item = Reference<'_>> {
    PATTERNS.iter().flat_map(move |(pattern, start)| {
        let mut at = 0;
        from_fn(move || {
            loop {
                let rest = text.get(at..)?;
                let from = at + rest.find(start)? + start.len();
                let after = text.get(from..)?;
                match pattern.matches(after) {
                    Ok((reference, rest)) => {
                        at = text.len() - rest.len();
                        return Some(reference);
                    }
                    Err(rest) => at = text.len() - rest.len(),
                }
            }
        })
    })
}

type Found<'t> = Result<(Reference<'t>, &'t str), &'t str>;

impl Pattern {
    fn matches(self, text: &str) -> Found<'_> {
        match self {
            Self::See => {
                let rest = spaces(text).ok_or(text)?;
                Ok(member(rest))
            }
            Self::Link => link(text),
            Self::Value => {
                let rest = spaces(text).ok_or(text)?;
                let (reference, rest) = word(rest).ok_or(text)?;
                let end = |c: char| is_space(c) || matches!(c, '#' | '}');
                let rest = rest.strip_prefix(end).ok_or(text)?;
                Ok((reference, rest))
            }
            Self::Throws | Self::Exception => {
                let rest = spaces(text).ok_or(text)?;
                word(rest).ok_or(text)
            }
            Self::Snippet => snippet(text),
            Self::Markdown => {
                let (reference, rest) = member(text);
                let rest = rest.strip_prefix(']').ok_or(text)?;
                Ok((reference, rest))
            }
        }
    }
}

fn spaces(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(is_space);
    (rest.len() < text.len()).then_some(rest)
}

fn word(text: &str) -> Option<(Reference<'_>, &str)> {
    if !text.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let rest = text.trim_start_matches(is_word);
    let name = text.strip_suffix(rest);
    Some((Reference { name, list: None }, rest))
}

fn member(text: &str) -> (Reference<'_>, &str) {
    let mut reference = Reference::default();
    let mut rest = text;
    if let Some((_, after)) = word(rest) {
        rest = after;
        while let Some((_, after)) = rest.strip_prefix('.').and_then(word) {
            rest = after;
        }
        reference.name = text.strip_suffix(rest);
    }
    if let Some(after) = rest.strip_prefix('#') {
        rest = after.trim_start_matches(is_word);
        if let Some(open) = rest.strip_prefix('(') {
            let is_listed =
                |c: char| is_word(c) || is_space(c) || matches!(c, '.' | ',' | '[' | ']');
            let after = open.trim_start_matches(is_listed);
            if let Some(closed) = after.strip_prefix(')') {
                reference.list = open.strip_suffix(after);
                rest = closed;
            }
        }
    }
    (reference, rest)
}

fn link(text: &str) -> Found<'_> {
    let after = text.strip_prefix("plain").unwrap_or(text);
    let rest = spaces(after).ok_or(text)?;
    let (reference, after_member) = member(rest);
    let end = |c: char| is_space(c) || c == '}';
    if let Some(rest) = after_member.strip_prefix(end) {
        return Ok((reference, rest));
    }
    if after.len() - rest.len() > 1 {
        return Ok((Reference::default(), rest));
    }
    Err(text)
}

fn snippet(text: &str) -> Found<'_> {
    const TARGET: &str = "target=";
    let after = text.trim_start_matches(is_space);
    let missed = if after.len() < text.len() {
        after
    } else {
        text
    };
    let after = after.strip_prefix("@link").ok_or(missed)?;
    let after = spaces(after).ok_or(after)?;
    let line = after.split(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}']);
    let line = line.into_iter().next().unwrap_or_default();
    let ended = after.get(line.len()..).unwrap_or_default();
    let at = line.find(TARGET).ok_or(ended)?;
    let rest = after.get(at + TARGET.len()..).unwrap_or_default();
    let quote = ['"', '\''];
    let (reference, rest) = member(rest.strip_prefix(quote).unwrap_or(rest));
    Ok((reference, rest.strip_prefix(quote).unwrap_or(rest)))
}
