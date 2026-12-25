use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::util::to_string_literal;

crate::regexes! {
    WHOLE = r#"\A(?:[\w\s\-,"'!#%&<>=;:`~/]|\\[^AbBdDgGhHkpPRwWXsSzZ0-9])+\z"#;
    SINGLE = r#"\A(?:[\w\s\-,"'!#%&<>=;:`~/]|\\[^AbBdDgGhHkpPRwWXsSzZ0-9])\z"#;
}

#[derive(Debug)]
pub struct Matched<'a> {
    pub pattern: &'a str,
    subject: Node<'a>,
    dot: &'a str,
}

impl Matched<'_> {
    #[must_use]
    pub fn replaced(&self, method: &str, text: impl AsRef<str>) -> String {
        let (subject, dot) = (self.subject.source(), self.dot);
        format!(
            "{subject}{dot}{method}({})",
            to_string_literal(text.as_ref())
        )
    }
}

#[must_use]
pub fn text(node: Node<'_>) -> Option<&str> {
    let mut parts = node.child_nodes();
    let (text, options) = (parts.next()?, parts.next()?);
    let is_plain = node.is(Kind::Regexp)
        && text.is(Kind::Str)
        && options.is(Kind::Regopt)
        && options.child_count() == 0;
    is_plain.then(|| text.str_value()).flatten()
}

#[must_use]
pub fn matched(node: Node<'_>, with_all_operators: bool) -> Option<Matched<'_>> {
    let dot = node.loc_dot().map_or(".", |dot| dot.source());
    let found = |pattern, subject| {
        Some(Matched {
            pattern,
            subject,
            dot,
        })
    };
    if node.is(Kind::MatchWithLvasgn) {
        return found(text(node.node(0)?)?, node.node(1)?);
    }
    let receiver = node.receiver()?;
    let [argument] = node.arguments()[..] else {
        return None;
    };
    if let Some(pattern) = text(argument).filter(|_| !node.is_method("===")) {
        return found(pattern, receiver);
    }
    let is_operator = node.is_method_in(&["match", "match?", "=~"])
        || (with_all_operators && node.is_method("==="));
    if node.is(Kind::Send) && is_operator {
        return found(text(receiver)?, argument);
    }
    None
}

fn is_safe_multiline(cx: &Cx<'_>) -> bool {
    cx.config.bool("SafeMultiline") != Some(false)
}

#[must_use]
pub fn whole(pattern: &str) -> Option<String> {
    WHOLE.is_match(pattern).then(|| unescape(pattern))
}

#[must_use]
pub fn single(pattern: &str) -> Option<String> {
    SINGLE.is_match(pattern).then(|| unescape(pattern))
}

#[must_use]
pub fn without_start(cx: &Cx<'_>, pattern: &str) -> Option<String> {
    let caret = || pattern.strip_prefix('^').filter(|_| !is_safe_multiline(cx));
    whole(pattern.strip_prefix("\\A").or_else(caret)?)
}

#[must_use]
pub fn without_end(cx: &Cx<'_>, pattern: &str) -> Option<String> {
    let dollar = || pattern.strip_suffix('$').filter(|_| !is_safe_multiline(cx));
    whole(pattern.strip_suffix("\\z").or_else(dollar)?)
}

fn number(digits: &str, radix: u32) -> Option<char> {
    char::from_u32(u32::from_str_radix(digits, radix).ok()?)
}

fn leading(text: &str, most: usize, is_digit: fn(char) -> bool) -> &str {
    let count = text.chars().take(most).take_while(|c| is_digit(*c)).count();
    &text[..count]
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(escaped) = rest.chars().next() else {
            out.push('\\');
            break;
        };
        rest = &rest[escaped.len_utf8()..];
        let hex = leading(rest, 4, |c| c.is_ascii_hexdigit());
        match escaped {
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            'e' => out.push('\x1b'),
            'f' => out.push('\x0c'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            's' => out.push(' '),
            't' => out.push('\t'),
            'v' => out.push('\x0b'),
            '\n' => {}
            'x' if !hex.is_empty() => {
                let digits = &hex[..hex.len().min(2)];
                out.extend(number(digits, 16));
                rest = &rest[digits.len()..];
            }
            'u' if hex.len() == 4 => {
                out.extend(number(hex, 16));
                rest = &rest[4..];
            }
            other => out.push(other),
        }
    }
    out.push_str(rest);
    out
}
