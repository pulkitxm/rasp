use oxc_formatter_core::spec::cjk;

use super::ast::{Kind, Node, Position, WordKind};

pub fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || (!c.is_ascii() && cjk::is_punctuation(c))
}

fn is_edge_punctuation(c: Option<char>) -> bool {
    c.is_some_and(|c| c.len_utf16() == 1 && is_punctuation(c))
}

fn push_word(out: &mut Vec<Node>, value: &str, kind: WordKind) {
    if let Some(Node { kind: Kind::Word { value: previous, kind: last, .. }, .. }) = out.last() {
        let latin_beside_punctuation = matches!(
            (*last, kind),
            (WordKind::NonCjk, WordKind::CjkPunctuation)
                | (WordKind::CjkPunctuation, WordKind::NonCjk)
        );
        if !latin_beside_punctuation
            && !previous.contains('\u{3000}')
            && !value.contains('\u{3000}')
        {
            out.push(Node::new(Kind::Whitespace(""), Position::default()));
        }
    }
    let punctuation = kind == WordKind::CjkPunctuation;
    let plain = kind == WordKind::NonCjk;
    out.push(Node::new(
        Kind::Word {
            value: value.to_string(),
            kind,
            leading_punctuation: punctuation
                || (plain && is_edge_punctuation(value.chars().next())),
            trailing_punctuation: punctuation
                || (plain && is_edge_punctuation(value.chars().next_back())),
        },
        Position::default(),
    ));
}

fn cjk_kind(c: char) -> WordKind {
    if is_punctuation(c) {
        WordKind::CjkPunctuation
    } else if cjk::is_hangul(c) {
        WordKind::KLetter
    } else {
        WordKind::CjLetter
    }
}

fn split_word(out: &mut Vec<Node>, word: &str) {
    let mut start = 0;
    let mut chars = word.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        if !cjk::is_cjk(c) {
            continue;
        }
        if start < index {
            push_word(out, &word[start..index], WordKind::NonCjk);
        }
        let mut end = index + c.len_utf8();
        if let Some((_, selector)) = chars.next_if(|(_, next)| cjk::is_variation_selector(*next)) {
            end += selector.len_utf8();
        }
        push_word(out, &word[index..end], cjk_kind(c));
        start = end;
    }
    if start < word.len() {
        push_word(out, &word[start..], WordKind::NonCjk);
    }
}

pub fn split(text: &str) -> Vec<Node> {
    let is_space = |c: char| matches!(c, '\t' | '\n' | ' ');
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let after = rest.trim_start_matches(is_space);
        if after.len() < rest.len() {
            let newline = rest[..rest.len() - after.len()].contains('\n');
            let value = if newline { "\n" } else { " " };
            out.push(Node::new(Kind::Whitespace(value), Position::default()));
        }
        let end = after.find(is_space).unwrap_or(after.len());
        split_word(&mut out, &after[..end]);
        rest = &after[end..];
    }
    out
}

pub fn spaces_cjk(words: &[Node]) -> bool {
    let kind = |node: &Node| match node.kind {
        Kind::Word { kind, .. } => Some(kind),
        _ => None,
    };
    let mut spaced = 0usize;
    let mut joined = 0usize;
    for window in words.windows(3) {
        let Kind::Whitespace(value) = window[1].kind else { continue };
        let mixed = matches!(
            (kind(&window[0]), kind(&window[2])),
            (Some(WordKind::CjLetter), Some(WordKind::NonCjk))
                | (Some(WordKind::NonCjk), Some(WordKind::CjLetter))
        );
        match value {
            " " if mixed => spaced += 1,
            "" if mixed => joined += 1,
            _ => {}
        }
    }
    spaced > joined
}
