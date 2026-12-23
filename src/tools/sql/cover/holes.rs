use super::super::lexer::{Kind, Token};
use super::{Cover, Covers, span};

const NAME: &str = "_0";
const QUERY: &str = "SELECT 1";
const BEFORE_A_QUERY: &[&str] = &["as", "from", "join", "union", "all", "exists", "using"];

fn is_tag(token: &Token<'_>) -> bool {
    token.kind == Kind::Quoted
        && ["{%", "{#"]
            .iter()
            .any(|start| token.text.starts_with(start))
}

fn is_hole(token: &Token<'_>) -> bool {
    token.kind == Kind::Quoted
        && ["{{", "${", "$(", "%s", "%d", "%("]
            .iter()
            .any(|start| token.text.starts_with(start))
}

fn touch(left: &Token<'_>, right: &Token<'_>) -> bool {
    left.start + left.text.len() == right.start
}

pub(super) fn cover(text: &str, tokens: &[Token<'_>], covers: &mut Covers) {
    let mut at = 0;
    let mut opens = true;
    while let Some(token) = tokens.get(at) {
        let next = tokens.get(at + 1);
        let braced = match (token.text, next, tokens.get(at + 2)) {
            ("{", Some(name), Some(close))
                if name.kind == Kind::Word
                    && close.text == "}"
                    && touch(token, name)
                    && touch(name, close) =>
            {
                Some(token.start..close.start + 1)
            }
            _ => None,
        };
        let hole = braced.clone().or_else(|| is_hole(token).then(|| span(token)));
        if is_tag(token) {
            covers.add(Cover::hiding(span(token)));
            covers.holes = true;
        } else if let Some(hole) = hole {
            let before = at.checked_sub(1).and_then(|at| tokens.get(at));
            let width = if braced.is_some() { 3 } else { 1 };
            let after = tokens.get(at + width);
            let is_query = before.is_some_and(|before| before.text == "(")
                && after.is_some_and(|after| after.text == ")")
                && at
                    .checked_sub(2)
                    .and_then(|at| tokens.get(at))
                    .is_some_and(|word| {
                        BEFORE_A_QUERY
                            .iter()
                            .any(|name| word.text.eq_ignore_ascii_case(name))
                    });
            let line_end = text.get(hole.end..).unwrap_or_default();
            let is_alone = opens && line_end.trim_start_matches([' ', '\t', '\r']).starts_with('\n');
            covers.add(if is_query {
                Cover::new(hole, QUERY)
            } else if is_alone {
                Cover::hiding(hole)
            } else {
                Cover::new(hole, NAME)
            });
            covers.holes = true;
            at += width;
            opens = is_alone;
            continue;
        }
        opens = token.text == ";" || token.kind == Kind::Raw || (opens && is_tag(token));
        at += 1;
    }
}
