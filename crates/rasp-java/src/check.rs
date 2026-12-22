use crate::lexer::lex;
use crate::literal::{string_value, text_block_value};
use crate::text::is_java_whitespace;
use crate::token::{Lexed, SyntaxError, TokenKind};

fn signature(source: &str, lexed: &Lexed) -> (Vec<String>, Vec<String>) {
    let mut code: Vec<String> = Vec::new();
    let mut modifiers: Vec<String> = Vec::new();
    let tokens = &lexed.tokens;
    let mut in_string = false;
    let mut in_import = false;
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        let text = &source[token.start as usize..token.end as usize];
        at += 1;
        if in_import {
            in_import = token.kind != TokenKind::Semicolon;
            continue;
        }
        if in_string
            && text == "+"
            && tokens
                .get(at)
                .is_some_and(|next| next.kind == TokenKind::StringLiteral)
        {
            continue;
        }
        let string = token.kind == TokenKind::StringLiteral;
        match text {
            "import" => in_import = true,
            ";" | "(" | ")" => {}
            "public" | "protected" | "private" | "abstract" | "default" | "static" | "sealed"
            | "non" | "-" | "final" | "transient" | "volatile" | "synchronized" | "native"
            | "strictfp" => modifiers.push(text.to_owned()),
            _ if string => {
                let value = string_value(&text[1..text.len() - 1]);
                match code.last_mut() {
                    Some(last) if in_string => last.push_str(&value),
                    _ => code.push(format!("\"{value}")),
                }
            }
            _ if token.kind == TokenKind::TextBlock => {
                code.push(format!("\"{}", text_block_value(text)));
            }
            _ if text.bytes().all(|byte| byte == b'>') => {
                code.extend(text.chars().map(String::from));
            }
            _ => code.push(text.to_owned()),
        }
        in_string = string;
    }
    modifiers.sort_unstable();
    (code, modifiers)
}

fn comments(source: &str, lexed: &Lexed) -> String {
    let mut out = String::new();
    for comment in &lexed.comments {
        let mut rest = &source[comment.start as usize..comment.end as usize];
        while let Some(c) = rest.chars().next() {
            if let Some(end) = layout_tag_end(rest) {
                rest = &rest[end..];
                continue;
            }
            if !is_java_whitespace(c) && !matches!(c, '/' | '*') {
                out.push(c.to_ascii_lowercase());
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn layout_tag_end(text: &str) -> Option<usize> {
    let tag = text.strip_prefix('<')?;
    let tag = tag.strip_prefix('/').unwrap_or(tag);
    let name = &tag[..tag.find(|c: char| !c.is_ascii_alphanumeric())?];
    ["p", "li", "dt", "dd"]
        .iter()
        .any(|layout| name.eq_ignore_ascii_case(layout))
        .then(|| text.find('>'))?
        .map(|at| at + 1)
}

pub fn same_meaning(before: &str, after: &str) -> Result<(), SyntaxError> {
    let old = lex(before)?;
    let new = lex(after)?;
    let problem = if signature(before, &old) != signature(after, &new) {
        "formatting would change the code, so the file is left as it is"
    } else if comments(before, &old) != comments(after, &new) {
        "formatting would change a comment, so the file is left as it is"
    } else {
        return Ok(());
    };
    Err(SyntaxError {
        offset: 0,
        message: problem.to_owned(),
    })
}
