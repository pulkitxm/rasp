/*! Preprocessor directives and branches, ported from
`clang/lib/Format/UnwrappedLineParser.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::kinds::{Kind, Kw, Pp, TT, WordInfo};
use crate::style::PPDirectiveIndentStyle;

use super::{Branch, BranchKind, IncludeGuardState, Target, UnwrappedLineParser};

impl UnwrappedLineParser<'_, '_> {
    pub(super) fn parse_pp_directive(&mut self) {
        let previous_line_level = self.line.level;
        self.tokens.enter_macro();
        self.line.level = 0;
        self.line.in_pp_directive = true;

        self.parse_pp_directive_body();

        if let Some(tok) = self.tokens.leave_macro() {
            self.format_tok = tok;
        }
        self.line.in_pp_directive = false;
        self.line.in_macro_body = false;
        self.line.level = previous_line_level;
    }

    fn parse_pp_directive_body(&mut self) {
        self.next_token();
        if !self.format_tok.has_ident.get() {
            self.parse_pp_unknown();
            return;
        }
        match self.format_tok.word.get().pp {
            Pp::Define => self.parse_pp_define(),
            Pp::If => self.parse_pp_if(false),
            Pp::Ifdef | Pp::Ifndef => self.parse_pp_if(true),
            Pp::Else | Pp::Elifdef | Pp::Elifndef | Pp::Elif => self.parse_pp_else(),
            Pp::Endif => self.parse_pp_end_if(),
            Pp::Pragma => self.parse_pp_pragma(),
            Pp::Error | Pp::Warning => {
                self.next_token();
                if !self.eof() && self.is_cpp {
                    self.format_tok.set_finalized_type(TT::AfterPPDirective);
                }
                self.parse_pp_unknown();
            }
            _ => self.parse_pp_unknown(),
        }
    }

    fn conditional_compilation_condition(&mut self, unreachable: bool) {
        let mut line = self.current_lines().len();
        if self.target == Target::PreprocessorDirectives {
            line += self.lines.len();
        }
        let kind = if unreachable
            || self
                .pp_stack
                .last()
                .is_some_and(|branch| branch.kind == BranchKind::Unreachable)
        {
            BranchKind::Unreachable
        } else {
            BranchKind::Conditional
        };
        self.pp_stack.push(Branch { kind, line });
    }

    fn branch_index(&self) -> Option<usize> {
        usize::try_from(self.pp_branch_level).ok()
    }

    fn note_branch_place(&mut self) {
        if let Some(places) = &mut self.branch_places {
            places.note(&self.pp_chain_branch_index);
        }
    }

    pub(super) fn conditional_compilation_start(&mut self, unreachable: bool) {
        self.pp_branch_level += 1;
        let level = self.branch_index().unwrap_or(0);
        if level == self.pp_level_branch_index.len() {
            self.pp_level_branch_index.push(0);
            self.pp_level_branch_count.push(0);
        }
        self.pp_chain_branch_index
            .push(if unreachable { -1 } else { 0 });
        self.note_branch_place();
        let skip = self
            .pp_level_branch_index
            .get(level)
            .is_some_and(|index| *index > 0);
        self.conditional_compilation_condition(unreachable || skip);
    }

    pub(super) fn conditional_compilation_alternative(&mut self) {
        self.pp_stack.pop();
        if let Some(top) = self.pp_chain_branch_index.last_mut() {
            *top += 1;
        }
        self.note_branch_place();
        let index = self
            .branch_index()
            .and_then(|level| self.pp_level_branch_index.get(level));
        let unreachable = match (index, self.pp_chain_branch_index.last()) {
            (Some(index), Some(top)) => index != top,
            _ => false,
        };
        self.conditional_compilation_condition(unreachable);
    }

    pub(super) fn conditional_compilation_end(&mut self) {
        if let Some(level) = self.branch_index()
            && let Some(top) = self.pp_chain_branch_index.last()
            && let Some(count) = self.pp_level_branch_count.get_mut(level)
            && top + 1 > *count
        {
            *count = top + 1;
        }
        if self.pp_branch_level > -1 {
            self.pp_branch_level -= 1;
        }
        self.pp_chain_branch_index.pop();
        self.pp_stack.pop();
    }

    fn parse_pp_if(&mut self, if_def: bool) {
        let if_ndef = self.format_tok.is(Pp::Ifndef);
        self.next_token();
        let mut unreachable = false;
        if !if_def && (self.format_tok.is(Kind::KwFalse) || self.format_tok.text.get() == "0") {
            unreachable = true;
        }
        if if_def && !if_ndef && self.format_tok.text.get() == "SWIG" {
            unreachable = true;
        }
        self.conditional_compilation_start(unreachable);
        let if_condition = self.format_tok;
        let mut maybe_include_guard = if_ndef;
        if self.include_guard == IncludeGuardState::Inited
            && maybe_include_guard
            && self.lines.iter().any(|line| {
                line.tokens
                    .first()
                    .is_some_and(|first| first.tok.is_not(Kind::Comment))
            })
        {
            maybe_include_guard = false;
            self.include_guard = IncludeGuardState::Rejected;
        }
        self.pp_branch_level -= 1;
        self.parse_pp_unknown();
        self.pp_branch_level += 1;
        if self.include_guard == IncludeGuardState::Inited && maybe_include_guard {
            self.include_guard = IncludeGuardState::IfNdefed;
            self.include_guard_token = Some(if_condition);
        }
    }

    fn parse_pp_else(&mut self) {
        if self.include_guard == IncludeGuardState::Defined && self.pp_branch_level == 0 {
            self.include_guard = IncludeGuardState::Rejected;
        }
        if self.pp_branch_level == -1 {
            self.conditional_compilation_start(true);
        }
        self.conditional_compilation_alternative();
        self.pp_branch_level -= 1;
        self.parse_pp_unknown();
        self.pp_branch_level += 1;
    }

    fn parse_pp_end_if(&mut self) {
        self.conditional_compilation_end();
        self.parse_pp_unknown();
    }

    fn parse_pp_define(&mut self) {
        self.next_token();

        if !self.format_tok.has_ident.get() {
            self.include_guard = IncludeGuardState::Rejected;
            self.include_guard_token = None;
            self.parse_pp_unknown();
            return;
        }

        let mut maybe_include_guard = false;
        if self.include_guard == IncludeGuardState::IfNdefed
            && self
                .include_guard_token
                .is_some_and(|guard| guard.text.get() == self.format_tok.text.get())
        {
            self.include_guard = IncludeGuardState::Defined;
            self.include_guard_token = None;
            if self.lines.iter().any(|line| {
                line.tokens
                    .first()
                    .is_some_and(|first| first.tok.is_none_of((Kind::Comment, Kind::Hash)))
            }) {
                self.include_guard = IncludeGuardState::Rejected;
            }
            maybe_include_guard = self.include_guard == IncludeGuardState::Defined;
        }

        self.format_tok.kind.set(Kind::Identifier);
        self.format_tok.set_word(WordInfo {
            kind: Kind::Identifier,
            kw: Kw::InternalIdentAfterDefine,
            ..WordInfo::default()
        });
        self.next_token();

        if maybe_include_guard && !self.eof() {
            self.include_guard = IncludeGuardState::Rejected;
        }

        if self.format_tok.is(Kind::LParen) && !self.format_tok.has_whitespace_before() {
            self.parse_parens(TT::Unknown, false);
        }
        self.indent_directive();
        self.add_unwrapped_line();
        self.increase_level();

        let guard_level = i32::from(self.include_guard != IncludeGuardState::Defined);
        self.line.pp_level = (self.pp_branch_level + guard_level).cast_unsigned();

        if self.eof() {
            return;
        }

        self.line.in_macro_body = true;

        if !self.style.skip_macro_definition_body {
            self.parse_file();
            return;
        }

        for comment in &self.comments_before_next_token {
            comment.finalized.set(true);
        }

        loop {
            self.format_tok.finalized.set(true);
            self.format_tok = self.tokens.next_token();
            if self.eof() {
                break;
            }
        }

        self.add_unwrapped_line();
    }

    fn parse_pp_pragma(&mut self) {
        self.line.in_pragma_directive = true;
        self.parse_pp_unknown();
    }

    fn parse_pp_unknown(&mut self) {
        while !self.eof() {
            self.next_token();
        }
        self.indent_directive();
        self.add_unwrapped_line();
    }

    fn indent_directive(&mut self) {
        if self.style.indent_pp_directives != PPDirectiveIndentStyle::None {
            self.line.level = self
                .line
                .level
                .wrapping_add((self.pp_branch_level + 1).cast_unsigned());
        }
    }
}
