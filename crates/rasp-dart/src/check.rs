use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use crate::ast::{Ast, Entity, Node, NodeId};
use crate::token::TokenId;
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
                let text = ast.lexeme(token);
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
            for word in ast.comment_text(comment).split_whitespace() {
                hasher.write(word.as_bytes());
            }
            hasher.write_u8(0xff);
        }
        let next = ast.next(token);
        if next == token {
            return hasher.finish();
        }
        token = next;
    }
}
