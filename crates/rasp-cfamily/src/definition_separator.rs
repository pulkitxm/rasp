/*! Empty lines between definition blocks, ported from
`clang/lib/Format/DefinitionBlockSeparator.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::analyzer::{Analyzer, Context};
use crate::kinds::{Kind, Pp, TT};
use crate::lexer::is_clang_format_on;
use crate::line::Line;
use crate::replacements::Replacements;
use crate::style::{FormatStyle, LineEndingStyle, SeparateDefinitionStyle};
use crate::token::{OptTok, Tok};
use crate::whitespace::WhitespaceManager;

#[derive(Default)]
pub struct DefinitionBlockSeparator;

impl Analyzer for DefinitionBlockSeparator {
    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut result = Replacements::default();
        separate_blocks(context.env.code, style, lines, &mut result);
        (result, 0)
    }
}

pub fn uses_crlf(style: &FormatStyle, code: &str) -> bool {
    if style.line_ending > LineEndingStyle::CRLF {
        WhitespaceManager::input_uses_crlf(code, style.line_ending == LineEndingStyle::DeriveCRLF)
    } else {
        style.line_ending == LineEndingStyle::CRLF
    }
}

fn bracket_level_change(tok: Tok<'_>) -> i32 {
    if tok.is((Kind::LBrace, Kind::LParen, Kind::LSquare)) {
        1
    } else if tok.is((Kind::RBrace, Kind::RParen, Kind::RSquare)) {
        -1
    } else {
        0
    }
}

fn is_likely_definition(line: Line<'_>, exclude_enum: bool) -> bool {
    if (line.might_be_function_decl.get() && line.might_be_function_definition())
        || line.starts_with_namespace()
    {
        return true;
    }
    let mut bracket_level = 0;
    let mut tok = Some(line.first);
    while let Some(current) = tok {
        if bracket_level == 0 {
            if current.is((Kind::KwClass, Kind::KwStruct, Kind::KwUnion)) {
                return true;
            }
            if !exclude_enum && current.is(Kind::KwEnum) {
                return true;
            }
        }
        bracket_level += bracket_level_change(current);
        tok = current.nxt();
    }
    false
}

fn is_access_specifier(tok: Tok<'_>) -> bool {
    tok.is_access_specifier(true) || tok.is_objc_access_specifier()
}

fn is_pp_conditional(line: Line<'_>) -> bool {
    line.first.is(Kind::Hash)
        && line.first.nxt().is((
            Pp::If,
            Pp::Ifdef,
            Pp::Else,
            Pp::Ifndef,
            Pp::Elifndef,
            Pp::Elifdef,
            Pp::Elif,
            Pp::Endif,
        ))
}

struct Separator<'a, 's, 'l> {
    lines: &'l [Line<'a>],
    whitespaces: &'l WhitespaceManager<'a, 's>,
}

impl Separator<'_, '_, '_> {
    fn insert_replacement(&self, opening_line_index: usize, newlines: u32) {
        let Some(target) = self.lines.get(opening_line_index) else {
            return;
        };
        let tok = target.first;
        if tok.is(Kind::Comment) && is_clang_format_on(tok.text.get()) {
            return;
        }
        if tok.is(Kind::Eof) {
            return;
        }
        if is_access_specifier(tok)
            || (opening_line_index > 0
                && self
                    .lines
                    .get(opening_line_index - 1)
                    .is_some_and(|line| is_access_specifier(line.first)))
        {
            return;
        }
        if !target.affected.get() {
            return;
        }
        self.whitespaces.replace_whitespace(
            tok,
            newlines,
            tok.original_column.get(),
            tok.original_column.get(),
            None,
            false,
            0,
        );
    }

    fn follows_other_opening(&self, opening_line_index: usize) -> bool {
        opening_line_index == 0
            || self
                .lines
                .get(opening_line_index - 1)
                .is_some_and(|line| line.last().opens_scope() || is_pp_conditional(line))
    }

    fn has_enum_on_line(&self, index: usize) -> bool {
        let mut found_enum_keyword = false;
        let mut bracket_level = 0;
        let mut tok = self.lines.get(index).map(|line| line.first);
        while let Some(current) = tok {
            if bracket_level == 0 {
                if current.is(Kind::KwEnum) {
                    found_enum_keyword = true;
                } else if found_enum_keyword && current.is(Kind::LBrace) {
                    return true;
                }
            }
            bracket_level += bracket_level_change(current);
            tok = current.nxt();
        }
        found_enum_keyword
            && self
                .lines
                .get(index + 1)
                .is_some_and(|line| line.first.is(Kind::LBrace))
    }

    fn may_precede_definition(&self, operate_index: usize) -> bool {
        let Some(&line) = self.lines.get(operate_index) else {
            return false;
        };
        if is_likely_definition(line, false) {
            return false;
        }
        let next_line = self.lines.get(operate_index + 1);
        let first = line.first;

        if first.is(Kind::Comment) && !is_clang_format_on(first.text.get()) {
            let is_end_comment = first.newlines_before.get() == 1
                && next_line.is_some_and(|next| next.first.newlines_before.get() > 1);
            if !is_end_comment {
                return true;
            }
        }

        first.is(Kind::Identifier)
            && first.same(line.last())
            && next_line.is_some_and(|next| {
                next.might_be_function_decl.get()
                    && next.might_be_function_definition()
                    && next.first.newlines_before.get() == 1
                    && first.is(TT::FunctionLikeOrFreestandingMacro)
            })
    }

    fn start_of_definition(&self, opening_line_index: usize) -> usize {
        let mut index = opening_line_index;
        while index > 0 && self.may_precede_definition(index - 1) {
            index -= 1;
        }
        index
    }
}

fn separate_blocks<'a>(
    code: &'a str,
    style: &FormatStyle,
    lines: &[Line<'a>],
    result: &mut Replacements,
) {
    let is_never_style = style.separate_definition_blocks == SeparateDefinitionStyle::Never;
    let newline_count =
        u32::from(style.separate_definition_blocks == SeparateDefinitionStyle::Always) + 1;
    let whitespaces = WhitespaceManager::new(code, style, uses_crlf(style, code));
    let separator = Separator {
        lines,
        whitespaces: &whitespaces,
    };
    let mut index = 0;
    while let Some(line) = lines.get(index) {
        if line.in_pp_directive.get() {
            index += 1;
            continue;
        }
        let mut is_definition_block = false;

        if separator.has_enum_on_line(index) && !is_likely_definition(line, true) {
            is_definition_block = true;
            let opening = separator.start_of_definition(index);
            if !separator.follows_other_opening(opening) {
                separator.insert_replacement(opening, newline_count);
            } else if is_never_style {
                separator.insert_replacement(opening, u32::from(opening != 0));
            }
            let mut tok = Some(line.first);
            while let Some(current) = tok
                && current.is_not(Kind::RBrace)
            {
                tok = current.nxt();
            }
            if tok.is_none() {
                let rest = lines.iter().skip(index);
                index += rest
                    .take_while(|line| line.first.is_not(Kind::RBrace))
                    .count();
            }
        } else if line.first.closes_scope() {
            let Some((mut opening, mut opening_line)) = line
                .matching_opening_block_line_index
                .get()
                .and_then(|opening| Some((opening, *lines.get(opening)?)))
            else {
                index += 1;
                continue;
            };
            if line.first.starts_sequence((Kind::RBrace, Kind::KwCatch)) {
                index += 1;
                continue;
            }
            if opening_line.first.is(Kind::LBrace)
                && let Some(before) = opening.checked_sub(1)
                && let Some(line_before) = lines.get(before)
                && line_before.last().is_not(Kind::LBrace)
            {
                opening = before;
                opening_line = line_before;
            }
            if is_likely_definition(opening_line, false) {
                is_definition_block = true;
                opening = separator.start_of_definition(opening);
                if !separator.follows_other_opening(opening) {
                    if lines
                        .get(opening)
                        .is_some_and(|line| line.first.is_not(Kind::LBrace))
                    {
                        separator.insert_replacement(opening, newline_count);
                    }
                } else if is_never_style {
                    separator.insert_replacement(opening, u32::from(opening != 0));
                }
            }
        }

        if is_definition_block && let Some(target) = lines.get(index + 1) {
            if !target.first.closes_scope() && !is_pp_conditional(target) {
                let mut opening = index + 1;
                while opening + 1 < lines.len() && separator.may_precede_definition(opening) {
                    opening += 1;
                }
                if lines
                    .get(opening)
                    .is_some_and(|line| !is_likely_definition(line, false))
                {
                    separator.insert_replacement(index + 1, newline_count);
                }
            } else if is_never_style {
                separator.insert_replacement(index + 1, 1);
            }
        }
        index += 1;
    }
    for replacement in whitespaces.generate_replacements() {
        if result.add(replacement).is_err() {
            return;
        }
    }
}
