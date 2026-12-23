/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */
use super::text::is_letter_or_digit_unit;
use super::token::{Kind, Token};

pub(super) fn join_tokens(input: Vec<Token<'_>>, classic: bool) -> Vec<Token<'_>> {
    let mut output: Vec<Token<'_>> = Vec::with_capacity(input.len() + 8);
    let mut tokens = input.into_iter().peekable();
    while let Some(mut token) = tokens.next() {
        if token.kind != Kind::Literal {
            output.push(token);
            continue;
        }
        let space = loop {
            let space = tokens.next_if(|next| next.kind == Kind::Whitespace);
            let next = match (&space, tokens.peek()) {
                (Some(_), Some(next)) if next.kind == Kind::Literal => next,
                _ => break space,
            };
            if next.text.starts_with('@') {
                token.text.to_mut().push(' ');
            } else if !space
                .as_ref()
                .is_some_and(|space| continues_hyphen(&token, space, next))
            {
                break space;
            }
            token.text.to_mut().push_str(&next.text);
            drop(tokens.next());
        };
        if classic && follows_blank_line(&output) {
            output.push(Token::new(Kind::ParagraphOpen, "<p>"));
        }
        let link = is_link_start(&token.text);
        output.push(token);
        if let Some(mut space) = space {
            if link {
                space.kind = Kind::OptionalLineBreak;
            }
            output.push(space);
        }
    }
    output
}

fn follows_blank_line(output: &[Token<'_>]) -> bool {
    match output {
        [.., literal, space] => {
            literal.kind == Kind::Literal
                && matches!(space.kind, Kind::Whitespace | Kind::OptionalLineBreak)
                && space.has_multiple_newlines()
        }
        _ => false,
    }
}

fn continues_hyphen(before: &Token<'_>, space: &Token<'_>, next: &Token<'_>) -> bool {
    space.text.contains('\n')
        && !space.has_multiple_newlines()
        && before
            .text
            .strip_suffix('-')
            .is_some_and(|word| word.chars().next_back().is_some_and(is_word_char))
        && next.text.chars().next().is_some_and(is_word_char)
        && next
            .text
            .get(..next.first_fragment)
            .is_none_or(|first| !matches!(first, "and" | "or"))
}

fn is_word_char(ch: char) -> bool {
    ch == '_' || is_letter_or_digit_unit(ch)
}

fn is_link_start(text: &str) -> bool {
    text.strip_prefix("href=")
        .and_then(|rest| rest.strip_suffix('>'))
        .is_some_and(|url| !url.contains('>'))
}

pub(super) fn deindent_pre_code_blocks(input: Vec<Token<'_>>) -> Vec<Token<'_>> {
    if !input.iter().any(|token| token.kind == Kind::PreOpen) {
        return input;
    }
    let mut output = Vec::with_capacity(input.len() + 8);
    let mut tokens = input.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let opens_pre = token.kind == Kind::PreOpen;
        output.push(token);
        if !opens_pre {
            continue;
        }
        let newlines_start = output.len();
        while let Some(newline) = tokens.next_if(|next| next.kind == Kind::ForcedNewline) {
            output.push(newline);
        }
        let Some(first) = tokens.next() else {
            continue;
        };
        if first.kind != Kind::Literal || first.text.trim_start_matches([' ', '\t']) != "{@code" {
            output.push(first);
            continue;
        }
        output.truncate(newlines_start);
        output.push(Token::new(Kind::Literal, "{@code"));
        let mut block = Vec::new();
        while let Some(token) = tokens.next_if(|next| next.kind != Kind::PreClose) {
            block.push(token);
        }
        deindent_pre_code_block(&mut output, block);
    }
    output
}

fn deindent_pre_code_block<'a>(output: &mut Vec<Token<'a>>, mut block: Vec<Token<'a>>) {
    let is_newline = |token: &Token<'a>| token.kind == Kind::ForcedNewline;
    while block.last().is_some_and(is_newline) {
        drop(block.pop());
    }
    let leading = block.iter().take_while(|token| is_newline(token)).count();
    drop(block.drain(..leading));
    let Some(last) = block.last_mut() else {
        return;
    };
    let trailing_brace = last.kind == Kind::Literal && last.text.ends_with('}');
    if trailing_brace {
        _ = last.text.to_mut().pop();
        if last.text.is_empty() {
            drop(block.pop());
        } else {
            block.push(Token::new(Kind::ForcedNewline, "\n"));
        }
    }
    let trim = block
        .iter()
        .filter(|token| token.kind == Kind::Literal)
        .filter_map(|token| token.text.bytes().position(|byte| byte != b' '))
        .min()
        .unwrap_or(0);
    output.push(Token::new(Kind::ForcedNewline, "\n"));
    for mut token in block {
        if token.kind == Kind::Literal && token.text.len() > trim {
            token.text = match token.text {
                std::borrow::Cow::Borrowed(text) => text.get(trim..).unwrap_or(text).into(),
                std::borrow::Cow::Owned(mut text) => {
                    if text.is_char_boundary(trim) {
                        drop(text.drain(..trim));
                    }
                    text.into()
                }
            };
        }
        output.push(token);
    }
    if trailing_brace {
        output.push(Token::new(Kind::Literal, "}"));
    } else {
        output.push(Token::new(Kind::ForcedNewline, "\n"));
    }
}
