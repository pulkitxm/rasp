use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use crate::ast::{Ast, Entity, Node, NodeId};
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result};

const fn is_ignored(c: char) -> bool {
    matches!(
        c,
        ',' | '['
            | ']'
            | '{'
            | '}'
            | ';'
            | '\t'..='\r'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

pub(crate) fn same_code(before: &str, after: &str) -> Result<()> {
    let before = before.chars().filter(|&c| !is_ignored(c));
    let after = after.chars().filter(|&c| !is_ignored(c));
    if before.eq(after) {
        Ok(())
    } else {
        Err(Error::Unexpected(
            "formatting would change more than whitespace".into(),
        ))
    }
}

pub(crate) fn same_meaning(before: &Ast, after: &Ast) -> Result<()> {
    if tree_hash(before) != tree_hash(after) {
        return Err(Error::Unexpected(
            "formatting would change the syntax tree".into(),
        ));
    }
    if comments_hash(before) != comments_hash(after) {
        return Err(Error::Unexpected(
            "formatting would change the comments".into(),
        ));
    }
    Ok(())
}

fn tree_hash(ast: &Ast) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut stack = vec![Entity::Node(ast.root)];
    let mut children = Vec::new();
    while let Some(entity) = stack.pop() {
        match entity {
            Entity::Node(node) => {
                ast.node(node).name().hash(&mut hasher);
                let ignored = optional_token(ast, node);
                ast.node(node).entities(ast, &mut |entity| {
                    if ignored.is_none_or(|token| entity != Entity::Token(token)) {
                        children.push(entity);
                    }
                });
                children.len().hash(&mut hasher);
                stack.extend(children.drain(..).rev());
            }
            Entity::Token(token) => {
                let lexeme = if ast.kind(token) == TokenKind::ScriptTag {
                    ast.lexeme(token).trim_end()
                } else {
                    ast.lexeme(token)
                };
                let (quote, text) = split_blank_first_line(lexeme);
                quote.hash(&mut hasher);
                if text.contains('\r') {
                    text.replace("\r\n", "\n")
                        .replace('\r', "\n")
                        .hash(&mut hasher);
                } else {
                    text.hash(&mut hasher);
                }
            }
        }
    }
    hasher.finish()
}

fn split_blank_first_line(text: &str) -> (&str, &str) {
    let quote = ["\'\'\'", "r\'\'\'", "\"\"\"", "r\"\"\""]
        .into_iter()
        .find(|quote| text.starts_with(quote))
        .map_or(0, str::len);
    let (quote, content) = text.split_at(quote);
    let rest = content.trim_start_matches([' ', '\t']);
    if quote.is_empty() || !rest.starts_with(['\n', '\r']) {
        (quote, content)
    } else {
        (quote, rest)
    }
}

fn optional_token(ast: &Ast, node: NodeId) -> Option<TokenId> {
    match ast.node(node) {
        Node::BlockEnumBody(body) => body.semicolon,
        _ => None,
    }
}

fn comments_hash(ast: &Ast) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut token = ast.first_token;
    loop {
        for comment in ast.comments_before(token) {
            let text = ast.comment_text(comment);
            for word in text.split(|c: char| c.is_whitespace() || c == '\u{feff}') {
                hasher.write(word.as_bytes());
            }
        }
        let next = ast.next(token);
        if next == token {
            return hasher.finish();
        }
        token = next;
    }
}

#[cfg(test)]
mod tests {
    use crate::{Options, Version, format};

    #[test]
    fn a_blank_first_line_of_a_multiline_string_may_be_trimmed() {
        let source = "var a = '''  \n  b\n''';\n";
        let options = Options {
            language_version: Version::new(3, 6),
            ..Options::default()
        };
        assert_eq!(
            format(source, &options).as_deref(),
            Ok("var a = '''\n  b\n''';\n")
        );
    }
}
