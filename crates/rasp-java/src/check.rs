use crate::lexer::lex;
use crate::literal::{string_value, text_block_value};
use crate::token::{Lexed, SyntaxError, Token, TokenKind};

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

fn same_comments(before: (&str, &Lexed), after: (&str, &Lexed)) -> bool {
    let (old_header, old) = comments(before.0, before.1);
    let (new_header, new) = comments(after.0, after.1);
    same_words(&old, &new)
        && (same_words(&old_header.replace(' ', ""), &new_header.replace(' ', ""))
            || sorted_words(&old_header) == sorted_words(&new_header))
}

fn same_words(old: &str, new: &str) -> bool {
    let old = old.replace('\n', "");
    let mut parts = new.split('\n');
    let Some(mut rest) = parts.next().and_then(|first| old.strip_prefix(first)) else {
        return false;
    };
    for part in parts {
        let mark = part.chars().next().unwrap_or(' ');
        let text = part.trim_start_matches(mark);
        let fence = &part[..part.len() - text.len()];
        let after = rest.strip_prefix(fence).unwrap_or(rest);
        let Some(left) = after.strip_prefix(text) else {
            return false;
        };
        rest = left;
    }
    rest.is_empty()
}

fn is_bare_fence(line: &str) -> bool {
    let line = line.trim_matches([' ', '\t', '/', '>']);
    line.len() >= 3 && (line.bytes().all(|b| b == b'`') || line.bytes().all(|b| b == b'~'))
}

fn sorted_words(text: &str) -> Vec<&str> {
    let mut words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    words.sort_unstable();
    words
}

fn comments(source: &str, lexed: &Lexed) -> (String, String) {
    let header_end = header_end(source, lexed);
    let mut header = String::new();
    let mut rest = String::new();
    for comment in &lexed.comments {
        let text = words(&source[comment.start as usize..comment.end as usize]);
        if comment.start < header_end {
            header.push_str(&text);
        } else {
            rest.extend(text.split(' '));
        }
    }
    (header, rest)
}

fn header_end(source: &str, lexed: &Lexed) -> u32 {
    let tokens = &lexed.tokens;
    let last = |keyword: &str| {
        let is_keyword =
            |token: &Token| &source[token.start as usize..token.end as usize] == keyword;
        tokens.iter().rposition(is_keyword)
    };
    let code = match last("import").or_else(|| last("package")) {
        Some(at) => tokens[at..]
            .iter()
            .skip_while(|token| token.kind != TokenKind::Semicolon)
            .nth(1),
        None => tokens.first(),
    };
    code.map_or(u32::MAX, |token| token.start)
}

fn words(comment: &str) -> String {
    let mut out = String::with_capacity(comment.len());
    let mut rest = comment;
    let is_markdown = comment.starts_with("///");
    let mut starts_line = is_markdown;
    while let Some(c) = rest.chars().next() {
        if starts_line && rest.lines().next().is_some_and(is_bare_fence) {
            out.push_str(" \n");
        }
        starts_line = is_markdown && c == '\n';
        if let Some(end) = layout_tag_end(rest) {
            out.push(' ');
            rest = &rest[end..];
            continue;
        }
        if c <= ' ' || matches!(c, '/' | '*') {
            out.push(' ');
        } else if !(is_markdown && c == '>') {
            out.push(c.to_ascii_lowercase());
        }
        rest = &rest[c.len_utf8()..];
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
    } else if !same_comments((before, &old), (after, &new)) {
        "formatting would change a comment, so the file is left as it is"
    } else {
        return Ok(());
    };
    Err(SyntaxError {
        offset: 0,
        message: problem.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::same_meaning;

    #[test]
    fn a_fence_may_be_added_but_not_lost_or_changed() {
        let open = "/// a\n/// ```\n/// b\nclass A {}\n";
        let closed = "/// a\n/// ```\n/// b\n/// ```\nclass A {}\n";
        let longer = "/// a\n/// ````\n/// b\n/// ````\nclass A {}\n";
        assert!(same_meaning(open, closed).is_ok());
        assert!(same_meaning(closed, open).is_err());
        assert!(same_meaning(closed, longer).is_err());
        assert!(same_meaning(open, &closed.replace("/// b", "/// c")).is_err());
        assert!(same_meaning(open, &closed.replace("/// b\n", "")).is_err());
    }
}
