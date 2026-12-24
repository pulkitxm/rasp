/*! Fixing of the comments at the end of namespaces, ported from
`clang/lib/Format/NamespaceEndCommentsFixer.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::sync::LazyLock;

use crate::analyzer::{Analyzer, Context, KeptLines};
use crate::budget::{is_spent, push_repeated};
use crate::kinds::{Kind, TT};
use crate::line::Line;
use crate::posix_regex::PosixRegex;
use crate::replacements::{Replacement, Replacements};
use crate::style::FormatStyle;
use crate::token::{FormatToken, OptTok, Tok, TokenSet};
use crate::verify::{labels_only_a_namespace, name_parts};

static NAMESPACE_COMMENT: LazyLock<PosixRegex> = LazyLock::new(|| {
    PosixRegex::new(
        "^/[/*] *(end (of )?)? *(anonymous|unnamed)? *\
         namespace( +([a-zA-Z0-9:_ ]+))?\\.? *(\\*/)?$",
        true,
    )
});

static NAMESPACE_MACRO_COMMENT: LazyLock<PosixRegex> = LazyLock::new(|| {
    PosixRegex::new(
        "^/[/*] *(end (of )?)? *(anonymous|unnamed)? *\
         ([a-zA-Z0-9_]+)\\(([a-zA-Z0-9:_]*|\".+\")\\)\\.? *(\\*/)?$",
        true,
    )
});

static NAME_COMMENT: LazyLock<PosixRegex> =
    LazyLock::new(|| PosixRegex::new("^/[/*] *( +([a-zA-Z0-9:_]+))?\\.? *(\\*/)?$", true));

fn process_tokens<'a>(
    tok: Option<Tok<'a>>,
    start: Kind,
    end: Kind,
    mut visit: impl FnMut(Tok<'a>),
) -> Option<Tok<'a>> {
    let mut tok = tok;
    if tok.is_none_or_not(start) {
        return tok;
    }
    let mut nest_level = 0;
    while let Some(current) = tok {
        if current.is(start) {
            nest_level += 1;
        } else if current.is(end) {
            nest_level -= 1;
        }
        visit(current);
        tok = current.next_non_comment();
        if nest_level <= 0 {
            break;
        }
    }
    tok
}

fn skip_attribute(tok: Option<Tok<'_>>) -> Option<Tok<'_>> {
    let current = tok?;
    if current.is_attribute() {
        process_tokens(
            current.next_non_comment(),
            Kind::LParen,
            Kind::RParen,
            |_| {},
        )
    } else if current.is(Kind::LSquare) {
        process_tokens(tok, Kind::LSquare, Kind::RSquare, |_| {})
    } else {
        tok
    }
}

fn compute_name(namespace_tok: Tok<'_>) -> String {
    let mut name = String::new();
    let mut tok = namespace_tok.next_non_comment();
    if namespace_tok.is(TT::NamespaceMacro) {
        tok = tok.and_then(FormatToken::next_non_comment);
        while let Some(current) = tok
            && current.is_none_of((Kind::RParen, Kind::Comma))
        {
            name.push_str(current.text.get());
            tok = current.next_non_comment();
        }
        return name;
    }
    tok = skip_attribute(tok);

    let mut first_name = String::new();
    let mut first: Option<Tok<'_>> = None;
    while let Some(current) = tok
        && current.is_none_of((Kind::LBrace, Kind::Coloncolon, Kind::LParen))
    {
        if let Some(first) = first {
            first_name.push_str(first.text.get());
        }
        first = Some(current);
        tok = current.next_non_comment();
    }

    if first.is_some() {
        tok = first;
    }
    tok = skip_attribute(tok);

    first = None;
    let mut is_previous_coloncolon = false;
    let mut has_coloncolon = false;
    let mut is_previous_inline = false;
    let mut name_finished = false;
    while let Some(current) = tok
        && current.is_not(Kind::LBrace)
    {
        if let Some(first_tok) = first {
            if !is_previous_inline && has_coloncolon && !is_previous_coloncolon {
                if first_tok.is(Kind::LParen) {
                    tok = process_tokens(first, Kind::LParen, Kind::RParen, |tok| {
                        name.push_str(tok.text.get());
                    });
                    first = tok;
                    continue;
                }
                if first_tok.is_not(Kind::Coloncolon) {
                    name_finished = true;
                    break;
                }
            }
            name.push_str(first_tok.text.get());
            is_previous_coloncolon = first_tok.is(Kind::Coloncolon);
            has_coloncolon = has_coloncolon || is_previous_coloncolon;
            if first_tok.is(Kind::KwInline) {
                name.push(' ');
                is_previous_inline = true;
            }
        }
        first = tok;
        tok = current.next_non_comment();
        let after_attribute = skip_attribute(tok);
        if !crate::token::same_tok(after_attribute, tok) {
            tok = after_attribute;
            first = tok;
        }
    }
    if !name_finished
        && let Some(first) = first
        && first.is_not(Kind::LBrace)
    {
        name.push_str(first.text.get());
    }
    if first_name.is_empty() || has_coloncolon {
        return name;
    }
    if !name.is_empty() {
        first_name.push(' ');
        first_name.push_str(&name);
    }
    first_name
}

fn compute_end_comment_text(
    namespace_name: &str,
    add_newline: bool,
    namespace_tok: Tok<'_>,
    spaces_to_add: u32,
) -> String {
    let mut text = "//".to_owned();
    push_spaces(&mut text, spaces_to_add);
    text.push_str(namespace_tok.text.get());
    let is_macro = namespace_tok.is(TT::NamespaceMacro);
    if is_macro {
        text.push('(');
    } else if !namespace_name.is_empty() {
        text.push(' ');
    }
    text.push_str(namespace_name);
    if is_macro {
        text.push(')');
    }
    if add_newline {
        text.push('\n');
    }
    text
}

fn push_spaces(text: &mut String, count: u32) {
    push_repeated(text, count, ' ');
}

fn end_comment(r_brace: Tok<'_>) -> Option<Tok<'_>> {
    r_brace.nxt().filter(|next| next.is(Kind::Comment))
}

fn is_valid_end_comment(comment: Tok<'_>, namespace_name: &str, namespace_tok: Tok<'_>) -> bool {
    let text = comment.text.get();
    let macro_groups = if namespace_tok.is(TT::NamespaceMacro) {
        NAMESPACE_MACRO_COMMENT.captures(text)
    } else {
        None
    };
    let groups = if let Some(groups) = macro_groups {
        if groups.get(4).copied().unwrap_or("") != namespace_tok.text.get() {
            return false;
        }
        groups
    } else {
        if namespace_tok.is_not(Kind::KwNamespace) {
            return false;
        }
        let Some(groups) = NAMESPACE_COMMENT.captures(text) else {
            return false;
        };
        groups
    };
    let group = |index: usize| groups.get(index).copied().unwrap_or("");
    let name_in_comment = group(5).trim_end_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
    if namespace_name.is_empty() && !name_in_comment.is_empty() {
        return false;
    }
    if !namespace_name.is_empty() && !group(3).is_empty() {
        return false;
    }
    if name_in_comment == namespace_name {
        return true;
    }

    let Some(next) = comment.nxt().filter(|next| next.is(TT::LineComment)) else {
        return false;
    };
    NAME_COMMENT
        .captures(next.text.get())
        .is_some_and(|groups| groups.get(2).copied().unwrap_or("") == namespace_name)
}

fn may_change(comment: Tok<'_>, style: &FormatStyle, namespace_name: &str) -> bool {
    labels_only_a_namespace(
        comment.text.get(),
        &style.namespace_macros,
        &name_parts(namespace_name),
    )
}

fn update_end_comment(comment: Tok<'_>, text: String, fixes: &mut Replacements) {
    let _ = fixes.add(Replacement::range(
        comment.start_of_non_whitespace(),
        comment.end_loc(),
        text,
    ));
}

pub fn namespace_token<'a>(line: Line<'a>, lines: &[Line<'a>]) -> Option<Tok<'a>> {
    if !line.affected.get() || line.in_pp_directive.get() || !line.starts_with((Kind::RBrace,)) {
        return None;
    }
    let start_line_index = line.matching_opening_block_line_index.get()?;
    let mut namespace_tok = lines.get(start_line_index)?.first;
    if namespace_tok.is(Kind::LBrace)
        && let Some(before) = start_line_index.checked_sub(1)
        && let Some(previous) = lines.get(before)
    {
        namespace_tok = previous.first;
        if previous.ends_with((Kind::Semi,)) {
            return None;
        }
    }
    namespace_tok.namespace_token()
}

pub fn namespace_token_text<'a>(line: Line<'a>, lines: &[Line<'a>]) -> &'a str {
    namespace_token(line, lines).map_or("", |tok| tok.text.get())
}

#[derive(Default)]
pub struct NamespaceEndCommentsFixer {
    visited: TokenSet,
}

impl Analyzer for NamespaceEndCommentsFixer {
    fn kept_lines(&self) -> KeptLines {
        KeptLines::All
    }

    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        (self.fixes(style, lines, &TokenSet::default()), 0)
    }
}

impl NamespaceEndCommentsFixer {
    pub fn fixes(
        &mut self,
        style: &FormatStyle,
        lines: &[Line<'_>],
        laid_out: &TokenSet,
    ) -> Replacements {
        let mut fixes = Replacements::default();

        let mut braces = 0;
        for line in lines {
            let mut tok = Some(line.first);
            while let Some(current) = tok {
                if current.is(Kind::LBrace) {
                    braces += 1;
                } else if current.is(Kind::RBrace) {
                    braces -= 1;
                }
                tok = current.nxt();
            }
        }
        if braces != 0 {
            return fixes;
        }

        let mut all_namespace_names = String::new();
        let mut start_line_index = usize::MAX;
        let mut namespace_token_name = "";
        let mut compacted_namespaces: usize = 0;
        for (index, &end_line) in lines.iter().enumerate() {
            if is_spent() {
                break;
            }
            let Some(namespace_tok) = namespace_token(end_line, lines) else {
                continue;
            };
            let Some(r_brace) = std::iter::successors(Some(end_line.first), |tok| tok.nxt())
                .find(|tok| tok.is_not(Kind::Comment))
            else {
                continue;
            };
            if laid_out.keeps(r_brace) || !self.visited.insert(r_brace) {
                continue;
            }
            let mut before_comment = r_brace;
            if let Some(next) = r_brace.nxt()
                && next.is(Kind::Semi)
            {
                before_comment = next;
            }
            if start_line_index == usize::MAX {
                start_line_index = opening_line_index(end_line);
            }
            let next_line = lines.get(index + 1).copied();
            let mut namespace_name = compute_name(namespace_tok);
            if style.compact_namespaces {
                if compacted_namespaces == 0 {
                    namespace_token_name = namespace_tok.text.get();
                }
                if let Some(next_line) = next_line
                    && namespace_token_name == namespace_token_text(next_line, lines)
                    && start_line_index
                        .wrapping_sub(compacted_namespaces)
                        .wrapping_sub(1)
                        == opening_line_index(next_line)
                    && !laid_out.keeps(next_line.first)
                    && !self.visited.contains(next_line.first)
                {
                    if let Some(comment) = end_comment(before_comment)
                        && may_change(comment, style, &namespace_name)
                    {
                        update_end_comment(comment, String::new(), &mut fixes);
                    }
                    compacted_namespaces += 1;
                    if !namespace_name.is_empty() {
                        all_namespace_names.insert_str(0, &namespace_name);
                        all_namespace_names.insert_str(0, "::");
                    }
                    continue;
                }
                namespace_name.push_str(&all_namespace_names);
                compacted_namespaces = 0;
                all_namespace_names.clear();
            }
            let mut after_comment = before_comment.nxt();
            if let Some(next) = after_comment
                && next.is(Kind::Comment)
            {
                after_comment = next.nxt();
            }
            if after_comment.is_none() {
                after_comment = next_line.map(|line| line.first);
            }
            let add_newline = after_comment
                .is_some_and(|next| next.newlines_before.get() == 0 && next.is_not(Kind::Eof));
            let end_comment_text = compute_end_comment_text(
                &namespace_name,
                add_newline,
                namespace_tok,
                style.spaces_in_line_comment_prefix.minimum,
            );
            if let Some(comment) = end_comment(before_comment) {
                if !is_valid_end_comment(comment, &namespace_name, namespace_tok)
                    && may_change(comment, style, &namespace_name)
                {
                    update_end_comment(comment, end_comment_text, &mut fixes);
                }
            } else {
                let line_count: usize = lines
                    .get(start_line_index.wrapping_add(1)..index)
                    .unwrap_or_default()
                    .iter()
                    .map(|line| line.size())
                    .sum();
                if line_count > style.short_namespace_lines as usize {
                    let mut text = String::new();
                    push_spaces(&mut text, style.spaces_before_trailing_comments);
                    text.push_str(&end_comment_text);
                    let _ = fixes.add(Replacement::new(before_comment.end_loc(), 0, text));
                }
            }
            start_line_index = usize::MAX;
        }
        fixes
    }
}

fn opening_line_index(line: Line<'_>) -> usize {
    line.matching_opening_block_line_index
        .get()
        .unwrap_or(usize::MAX)
}
