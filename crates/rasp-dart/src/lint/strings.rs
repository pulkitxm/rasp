use super::Linter;
use crate::ast::{Node, NodeId};
use crate::scanner::position;
use crate::token::TokenId;

const RULE: &str = "unnecessary_string_escapes";
const ESCAPED: &[u8] = b"\"'$\\nrfbtvxu";

#[derive(Clone, Copy)]
struct Quote {
    byte: u8,
    length: usize,
}

fn quote(lexeme: &str) -> Option<Quote> {
    let byte = *lexeme.as_bytes().first()?;
    if !matches!(byte, b'\'' | b'"') {
        return None;
    }
    let is_multiline = lexeme.len() >= 3 && lexeme.bytes().take(3).all(|c| c == byte);
    Some(Quote {
        byte,
        length: if is_multiline { 3 } else { 1 },
    })
}

pub(super) fn after_blank_first_line(contents: &str) -> usize {
    let bytes = contents.as_bytes();
    let mut at = 0;
    loop {
        at += usize::from(bytes.get(at) == Some(&b'\\'));
        match bytes.get(at) {
            Some(b' ' | b'\t') => at += 1,
            Some(b'\r') if bytes.get(at + 1) == Some(&b'\n') => return at + 2,
            Some(b'\r' | b'\n') => return at + 1,
            _ => return 0,
        }
    }
}

impl Linter<'_> {
    pub(super) fn string_escapes(&mut self, node: NodeId) {
        let ast = self.ast;
        match ast.node(node) {
            Node::SimpleStringLiteral(string) => {
                if let Some(quote) = quote(ast.lexeme(string.literal)) {
                    self.escapes(string.literal, quote, true, true);
                }
            }
            Node::StringInterpolation(string) => {
                let elements = ast.list(string.elements);
                let Some(quote) = quote(ast.lexeme(ast.begin(node))) else {
                    return;
                };
                for (index, &element) in elements.iter().enumerate() {
                    if let Node::InterpolationString(part) = ast.node(element) {
                        let is_last = index + 1 == elements.len();
                        self.escapes(part.contents, quote, index == 0, is_last);
                    }
                }
            }
            _ => {}
        }
    }

    fn escapes(&mut self, token: TokenId, quote: Quote, is_first: bool, is_last: bool) {
        let ast = self.ast;
        let lexeme = ast.lexeme(token);
        let offset = ast.token(token).offset as usize;
        let mut start = if is_first { quote.length } else { 0 };
        let end = if is_last {
            lexeme.len() - quote.length
        } else {
            lexeme.len()
        };
        if is_first && quote.length == 3 {
            start += after_blank_first_line(&lexeme[start..end]);
        }
        let text = &lexeme.as_bytes()[..end];
        let mut found = Vec::new();
        let mut quotes: Vec<(usize, bool)> = Vec::new();
        let mut at = start;
        loop {
            let is_escaped = text.get(at) == Some(&b'\\') && at + 1 < end;
            let place = at;
            at += usize::from(is_escaped);
            let current = text.get(at).copied();
            if is_escaped {
                let other = if quote.byte == b'\'' { b'"' } else { b'\'' };
                if current.is_some_and(|c| c == other || !ESCAPED.contains(&c)) {
                    found.push(place);
                }
            }
            if current == Some(quote.byte) {
                quotes.push((place, is_escaped));
            } else {
                if quote.length == 3 && quotes.len() < 3 {
                    found.extend(
                        quotes
                            .iter()
                            .filter(|(place, is_escaped)| {
                                *is_escaped && (!is_last || place + 2 != end)
                            })
                            .map(|(place, _)| *place),
                    );
                }
                quotes.clear();
            }
            if current.is_none() {
                break;
            }
            at += 1;
        }
        for place in found {
            let start = position(offset + place);
            self.report(
                RULE,
                start,
                start + 1,
                "Unnecessary escape in string literal.",
            );
        }
    }
}
