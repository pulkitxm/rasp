use sqruff_lib_core::dialects::init::DialectKind;

use super::lexer::{Kind, Lexer, Syntax};

type Follows = fn(&str) -> bool;

const TAGS: &[(&str, Follows)] = &[
    ("{{", |_| true),
    ("{%", |_| true),
    ("${", |_| true),
    ("#{", |_| true),
    ("<#", starts_with_a_letter),
    ("<%", |_| true),
    ("{", is_a_name_in_braces),
];

fn starts_with_a_letter(rest: &str) -> bool {
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    rest.starts_with(|letter: char| letter.is_ascii_alphabetic())
}

fn is_a_name_in_braces(rest: &str) -> bool {
    let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    rest.split_once('}')
        .is_some_and(|(name, _)| starts_with_a_letter(name) && name.chars().all(is_name))
}

pub(super) fn hint(text: &str) -> Option<String> {
    let syntax = Syntax::readings(DialectKind::Ansi, false)
        .into_iter()
        .next()?;
    let (start, tag) = Lexer::new(text, syntax)
        .filter(|token| token.kind != Kind::Comment)
        .find_map(|token| {
            let rest = text.get(token.start..)?;
            let (tag, _) = TAGS.iter().find(|(tag, follows)| {
                let after = rest.strip_prefix(tag);
                after.is_some_and(follows)
            })?;
            Some((token.start, *tag))
        })?;
    let line = memchr::memchr_iter(b'\n', text.as_bytes().get(..start)?).count() + 1;
    Some(format!(
        "it looks like a template with `{tag}` at line {line}"
    ))
}
