use sqruff_lib_core::dialects::init::DialectKind;

use super::super::lexer::{Kind, Token};
use super::{Cover, Covers, lexer, span, tokens};

const COMMAND: &str = "--";
const COMMAND_THAT_SENDS: &str = ";--";
const SENDS: &[&str] = &["\\g", "\\gexec", "\\gset", "\\gx", "\\gdesc", "\\crosstabview"];

fn is_command(text: &str, token: &Token<'_>, dialect: DialectKind) -> bool {
    if token.kind != Kind::Raw || token.text.contains('\n') || token.text.starts_with("/*") {
        return false;
    }
    let is_batch = first_word(token.text).eq_ignore_ascii_case("go");
    if dialect == DialectKind::Tsql && is_batch {
        return false;
    }
    let after = text
        .get(token.start + token.text.len()..)
        .unwrap_or_default();
    let rest = after.split('\n').next().unwrap_or_default().trim_start();
    rest.is_empty() || rest.starts_with("--")
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

pub(super) fn cover(
    text: &str,
    tokens: &[Token<'_>],
    dialect: DialectKind,
    covers: &mut Covers,
) {
    let mut open = false;
    for token in tokens {
        if !is_command(text, token, dialect) {
            open = token.text != ";" && token.kind != Kind::Raw;
            continue;
        }
        let word = first_word(token.text);
        let sends = SENDS.contains(&word)
            || word.eq_ignore_ascii_case("go")
            || token.text == "/";
        let shown = if open && sends {
            COMMAND_THAT_SENDS
        } else {
            COMMAND
        };
        covers.add(Cover::new(span(token), shown));
        open = false;
    }
}

fn command_lines(text: &str, dialect: DialectKind) -> Vec<&str> {
    tokens(text, dialect)
        .iter()
        .filter(|token| is_command(text, token, dialect))
        .map(|token| {
            let head = text.get(..token.start).unwrap_or_default();
            let start = head.rfind('\n').map_or(0, |found| found + 1);
            text.get(start..token.start + token.text.len())
                .unwrap_or_default()
        })
        .collect()
}

pub(in super::super) fn keeps_commands(before: &str, after: &str, dialect: DialectKind) -> bool {
    command_lines(before, dialect) == command_lines(after, dialect)
}

const STATEMENTS: &[&str] = &["select", "insert", "update", "delete", "with"];

pub(super) fn separate(text: &str, dialect: DialectKind, covers: &mut Covers) {
    let mut open = false;
    let mut depth = 0_usize;
    let mut separator: Option<Token<'_>> = None;
    for token in lexer(text, dialect) {
        if token.kind == Kind::Comment {
            let head = text.get(..token.start).unwrap_or_default();
            let is_apart = head.ends_with("\n\n") || head.ends_with("\n\r\n");
            if separator.is_none()
                && open
                && depth == 0
                && is_apart
                && token.text.starts_with("--")
                && !token.text.contains("noqa")
            {
                separator = Some(token);
            }
            continue;
        }
        let head = text.get(..token.start).unwrap_or_default();
        let starts = head.ends_with('\n')
            && STATEMENTS
                .iter()
                .any(|word| token.text.eq_ignore_ascii_case(word));
        if let Some(separator) = separator.take()
            && starts
        {
            covers.add(Cover::new(span(&separator), COMMAND_THAT_SENDS));
        }
        match token.text {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            _ => {}
        }
        open = token.text != ";" && token.kind != Kind::Raw;
    }
}
