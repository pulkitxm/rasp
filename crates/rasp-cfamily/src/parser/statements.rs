/*! Control statements, labels, namespaces and modules, ported from
`clang/lib/Format/UnwrappedLineParser.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::ops::Range;

use crate::budget::is_too_deep_to_parse;
use crate::kinds::{Kind, Kw, ObjC, TT};
use crate::line::UnwrappedLine;
use crate::style::{
    BraceBreakingStyle, BraceWrappingAfterControlStatementStyle, IndentGotoLabelStyle,
    LanguageKind, LanguageStandard, NamespaceIndentationKind,
};
use crate::token::{FormatToken, OptTok, Tok, is_a_declaration, is_a_hint};

use super::blocks::should_break_before_brace;
use super::{IfStmtKind, UnwrappedLineParser};

fn last_non_comment<'a>(line: &UnwrappedLine<'a>) -> Option<Tok<'a>> {
    line.tokens
        .iter()
        .rev()
        .map(|node| node.tok)
        .find(|tok| tok.is_not(Kind::Comment))
}

fn mark_optional_braces(left_brace: Option<Tok<'_>>) {
    let Some(left_brace) = left_brace else {
        return;
    };
    let Some(right_brace) = left_brace.matching() else {
        return;
    };
    left_brace.optional.set(true);
    right_brace.optional.set(true);
}

fn is_unmatched(left_brace: Option<Tok<'_>>) -> bool {
    left_brace.is_some_and(|left_brace| left_brace.matching().is_none())
}

fn is_partly_kept(line: &UnwrappedLine<'_>) -> bool {
    line.tokens.iter().any(|node| node.tok.finalized.get())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Attributes {
    None,
    Hints,
    Others,
}

fn last_attributes<'a>(tokens: impl DoubleEndedIterator<Item = Tok<'a>>) -> Attributes {
    let mut tokens = tokens.rev().filter(|tok| tok.is_not(Kind::Comment));
    if !tokens.next().is(Kind::RSquare) || !tokens.next().is(Kind::RSquare) {
        return Attributes::None;
    }
    let mut found = Attributes::Hints;
    let mut depth = 0_usize;
    while let Some(tok) = tokens.next() {
        if tok.is(Kind::Semi) {
            return Attributes::None;
        }
        if tok.is(Kind::RSquare) {
            depth += 1;
        } else if tok.is(Kind::LSquare) && depth > 0 {
            depth -= 1;
        } else if tok.is(Kind::LSquare) {
            return if tokens.next().is(Kind::LSquare) {
                found
            } else {
                Attributes::None
            };
        } else if tok.is_not(Kind::Comma) && !is_a_hint(tok.text.get()) {
            found = Attributes::Others;
        }
    }
    Attributes::None
}

impl<'a> UnwrappedLineParser<'a, '_> {
    fn has_modules(&self) -> bool {
        self.style.language != LanguageKind::C && self.style.standard >= LanguageStandard::Cpp20
    }

    pub(super) fn parse_module_decl(&mut self) -> bool {
        if !self.has_modules() {
            return false;
        }
        self.next_token();
        if self.format_tok.is_not(Kind::Identifier) {
            return false;
        }
        self.next_token();
        while self.format_tok.is_none_of((Kind::Semi, Kind::Eof)) {
            if self.format_tok.is(Kind::Colon) {
                self.format_tok.set_finalized_type(TT::ModulePartitionColon);
            }
            self.next_token();
        }
        self.next_token();
        self.line.is_module_or_import_decl = true;
        self.add_unwrapped_line();
        true
    }

    pub(super) fn parse_import_decl(&mut self) -> bool {
        if !self.has_modules() {
            return false;
        }
        self.next_token();
        if self.format_tok.is(Kind::Colon) {
            self.format_tok.set_finalized_type(TT::ModulePartitionColon);
            self.next_token();
        }
        if self
            .format_tok
            .is_none_of((Kind::Identifier, Kind::Less, Kind::StringLiteral))
        {
            return false;
        }
        while self.format_tok.is_none_of((Kind::Semi, Kind::Eof)) {
            if self.format_tok.is(Kind::Less) {
                self.next_token();
                while self
                    .format_tok
                    .is_none_of((Kind::Greater, Kind::Semi, Kind::Eof))
                {
                    self.format_tok
                        .set_finalized_type(TT::ImplicitStringLiteral);
                    self.next_token();
                }
            }
            self.next_token();
        }
        self.next_token();
        self.line.is_module_or_import_decl = true;
        self.add_unwrapped_line();
        true
    }

    fn keep_ancestor_braces(&mut self) {
        if !self.style.remove_braces_llvm {
            return;
        }
        if let [.., ancestor, _] = self.nested_too_deep.as_mut_slice() {
            *ancestor = true;
        }
        self.nested_too_deep.push(false);
    }

    fn parse_unbraced_body(&mut self, check_eof: bool) {
        let mut tok = None;
        if self.style.insert_braces
            && !self.line.in_pp_directive
            && self.preprocessor_directives.is_empty()
            && self.format_tok.is_not(Kind::Semi)
            && !self.is_at_an_attribute(self.tokens.position())
            && let Some(last) = self.line.tokens.last()
            && !last_non_comment(&self.line).is_some_and(FormatToken::is_attribute)
        {
            tok = if self.style.brace_wrapping.after_control_statement
                == BraceWrappingAfterControlStatementStyle::Never
            {
                last_non_comment(&self.line)
            } else {
                Some(last.tok)
            };
            tok = tok.filter(|tok| {
                tok.brace_count.get() >= 0
                    && !is_partly_kept(&self.line)
                    && last_attributes(self.line.tokens.iter().map(|node| node.tok))
                        != Attributes::Others
            });
            if let Some(tok) = tok {
                tok.brace_count.set(-1);
            }
        }

        let start = self.tokens.position();
        self.add_unwrapped_line();
        self.increase_level();
        self.line.unbraced_body_level = self.line.unbraced_body_level.wrapping_add(1);
        self.parse_statement();
        self.line.unbraced_body_level = self.line.unbraced_body_level.wrapping_sub(1);

        let may_be_several = self
            .statements
            .may_be_several(&(start..self.tokens.position()));
        let range = start..self.tokens.position();
        if (may_be_several
            || self.format_tok.is(Kind::Semi)
            || self.ends_inside_a_condition(&range)
            || self.may_lose_its_else(&range))
            && let Some(tok) = tok.take()
        {
            tok.brace_count.set(0);
        }
        if let Some(tok) = tok {
            let last = self
                .last_code_line()
                .filter(|line| !is_partly_kept(line))
                .and_then(|line| line.tokens.last());
            if let Some(last) = last {
                let brace_count = &last.tok.brace_count;
                brace_count.set(brace_count.get().wrapping_add(1));
            } else {
                tok.brace_count.set(0);
            }
        }

        if check_eof && self.eof() {
            self.add_unwrapped_line();
        }

        self.decrease_level();
    }

    pub(super) fn declares_a_name(&self, start: usize) -> bool {
        is_a_declaration(self.codes_of_a_body(start))
    }

    pub(super) fn codes_of_a_body(&self, start: usize) -> impl Iterator<Item = &'a str> {
        let tokens = self.all_tokens.get(start..).unwrap_or_default();
        tokens
            .iter()
            .filter(|tok| tok.is_not(Kind::Comment))
            .map(|tok| tok.text.get())
            .skip_while(|code| *code == "{")
    }

    pub(super) fn is_at_an_attribute(&self, at: usize) -> bool {
        let tokens = self.all_tokens.get(at..);
        let mut tokens = tokens
            .unwrap_or_default()
            .iter()
            .filter(|tok| tok.is_not(Kind::Comment));
        if !tokens.next().is_some_and(|tok| tok.is(Kind::LSquare))
            || !tokens.next().is_some_and(|tok| tok.is(Kind::LSquare))
        {
            return false;
        }
        let mut depth = 1_usize;
        let mut is_all_hints = true;
        while let Some(tok) = tokens.next() {
            if tok.is(Kind::Semi) {
                return false;
            }
            is_all_hints &= tok.is(Kind::RSquare) || is_a_hint(tok.text.get());
            if tok.is(Kind::LSquare) {
                depth += 1;
            } else if tok.is(Kind::RSquare) {
                depth -= 1;
                if depth == 0 {
                    return tokens.next().is_some_and(|tok| tok.is(Kind::RSquare))
                        && (is_all_hints || !tokens.next().is_some_and(|tok| tok.is(Kind::Semi)));
                }
            }
        }
        false
    }

    pub(super) fn attributes_before(&self, brace: usize) -> Attributes {
        let tokens = self.all_tokens.get(..brace).unwrap_or_default();
        last_attributes(tokens.iter().copied())
    }

    pub(super) fn follows_a_directive(&self, at: usize) -> bool {
        let starts_a_line = |tok: &Tok<'a>| tok.has_unescaped_newline.get() || tok.is_first.get();
        let before = self.all_tokens.get(..=at).unwrap_or_default();
        let mut before = before.iter().rev().peekable();
        let mut is_on_a_new_line = before.next().is_some_and(starts_a_line);
        while let Some(comment) = before.next_if(|tok| tok.is(Kind::Comment)) {
            is_on_a_new_line |= starts_a_line(comment);
        }
        is_on_a_new_line
            && before
                .find(|tok| starts_a_line(tok))
                .is_some_and(|first| first.is(Kind::Hash))
    }

    fn ends_inside_a_condition(&self, body: &Range<usize>) -> bool {
        if !self.statements.hold_a_directive(body) {
            return false;
        }
        let Some(last) = self.last_code_line().and_then(|line| line.tokens.last()) else {
            return false;
        };
        let mut depth = 0_usize;
        let mut starts_a_directive = false;
        for tok in self.all_tokens.get(body.clone()).unwrap_or_default() {
            if tok.same(last.tok) {
                break;
            }
            if std::mem::replace(&mut starts_a_directive, tok.is(Kind::Hash)) {
                match tok.text.get() {
                    "if" | "ifdef" | "ifndef" => depth += 1,
                    "else" | "elif" | "elifdef" | "elifndef" | "endif" if depth == 0 => {
                        return true;
                    }
                    "endif" => depth -= 1,
                    _ => {}
                }
            }
        }
        depth > 0
    }

    fn may_lose_its_else(&self, body: &Range<usize>) -> bool {
        if self.format_tok.is_not(Kind::KwElse) || !self.statements.hold_a_directive(body) {
            return false;
        }
        let mut depth = 0_isize;
        let mut open: Vec<isize> = Vec::new();
        let mut starts_a_directive = false;
        let mut holds_an_if = false;
        let mut is_split = false;
        for tok in self.all_tokens.get(body.clone()).unwrap_or_default() {
            if std::mem::replace(&mut starts_a_directive, tok.is(Kind::Hash)) {
                match tok.text.get() {
                    "if" | "ifdef" | "ifndef" => {
                        is_split |= depth == 0;
                        open.push(depth);
                    }
                    "else" | "elif" | "elifdef" | "elifndef" => {
                        is_split |= open.last() != Some(&depth);
                        depth = open.last().copied().unwrap_or(depth);
                    }
                    "endif" => is_split |= open.pop() != Some(depth),
                    _ => {}
                }
                continue;
            }
            holds_an_if |= tok.is(Kind::KwIf) || tok.is(TT::IfMacro);
            match tok.text.get() {
                "{" => depth += 1,
                "}" => {
                    depth -= 1;
                    is_split |= open.last().is_some_and(|before| depth < *before);
                }
                _ => {}
            }
        }
        is_split && holds_an_if
    }

    fn last_code_line(&self) -> Option<&UnwrappedLine<'a>> {
        self.current_lines()
            .iter()
            .rev()
            .find(|line| !line.in_pp_directive && last_non_comment(line).is_some())
    }

    fn handle_attributes(&mut self) {
        if self.format_tok.is_attribute() {
            self.next_token();
        } else if self.format_tok.is(Kind::LSquare) {
            self.handle_cpp_attributes();
        }
    }

    pub(super) fn handle_cpp_attributes(&mut self) -> bool {
        if !self.try_to_parse_simple_attribute() {
            return false;
        }
        self.parse_square(false);
        true
    }

    fn try_to_parse_simple_attribute(&mut self) -> bool {
        let stored_position = self.tokens.position();
        let is_attribute = self.sees_simple_attribute();
        self.tokens.set_position(stored_position);
        is_attribute
    }

    fn sees_simple_attribute(&mut self) -> bool {
        let mut tok = self.tokens.next_token();
        if tok.is_not(Kind::LSquare) {
            return false;
        }
        while tok.is_not(Kind::Eof) {
            if tok.is(Kind::RSquare) {
                break;
            }
            tok = self.tokens.next_token();
        }
        if tok.is(Kind::Eof) {
            return false;
        }
        if self.tokens.next_token().is_not(Kind::RSquare) {
            return false;
        }
        self.tokens.next_token().is_not(Kind::Semi)
    }

    pub(super) fn parse_if_then_else(
        &mut self,
        if_kind: Option<&mut IfStmtKind>,
        keep_braces: bool,
    ) -> Option<Tok<'a>> {
        if is_too_deep_to_parse() {
            self.next_token();
            return None;
        }
        let remove_braces = self.style.remove_braces_llvm;
        self.next_token();

        if self.format_tok.is(Kind::Exclaim) {
            self.next_token();
        }

        let mut keep_if_braces = true;
        if self.format_tok.is(Kind::KwConsteval) {
            self.next_token();
        } else {
            keep_if_braces = !remove_braces || keep_braces;
            if self
                .format_tok
                .is_one_of((Kind::KwConstexpr, Kind::Identifier))
            {
                self.next_token();
            }
            if self.format_tok.is(Kind::LParen) {
                self.format_tok.set_finalized_type(TT::ConditionLParen);
                self.parse_parens(TT::Unknown, false);
            }
        }
        self.handle_attributes();

        let mut needs_unwrapped_line = false;
        self.keep_ancestor_braces();

        let depth = self.nested_too_deep.len();
        let mut if_left_brace = None;
        let mut if_block_kind = IfStmtKind::NotIf;

        if self.format_tok.is(Kind::LBrace) {
            self.format_tok
                .set_finalized_type(TT::ControlStatementLBrace);
            if_left_brace = Some(self.format_tok);
            let old_level = self.enter_compound_statement();
            self.parse_block(
                false,
                1,
                true,
                keep_if_braces,
                Some(&mut if_block_kind),
                false,
            );
            self.set_previous_r_brace_type(TT::ControlStatementRBrace);
            if self.style.brace_wrapping.before_else {
                self.add_unwrapped_line();
            } else {
                needs_unwrapped_line = true;
            }
            self.line.level = old_level;
        } else {
            self.parse_unbraced_body(false);
        }

        if remove_braces {
            keep_if_braces = keep_if_braces
                || is_unmatched(if_left_brace)
                || self.is_nested_too_deep()
                || self.may_take_the_else(depth)
                || matches!(if_block_kind, IfStmtKind::IfOnly | IfStmtKind::IfElseIf);
        }

        let mut keep_else_braces = keep_if_braces;
        let mut else_left_brace = None;
        let mut kind = IfStmtKind::IfOnly;

        if self.format_tok.is(Kind::KwElse) {
            if remove_braces {
                if let Some(last) = self.nested_too_deep.last_mut() {
                    *last = false;
                }
                kind = IfStmtKind::IfElse;
            }
            self.next_token();
            self.handle_attributes();
            if self.format_tok.is(Kind::LBrace) {
                let followed_by_if = self.tokens.peek_next_token().is(Kind::KwIf);
                self.format_tok.set_finalized_type(TT::ElseLBrace);
                else_left_brace = Some(self.format_tok);
                let old_level = self.enter_compound_statement();
                let mut else_block_kind = IfStmtKind::NotIf;
                let if_l_brace = self.parse_block(
                    false,
                    1,
                    true,
                    keep_else_braces,
                    Some(&mut else_block_kind),
                    false,
                );
                self.set_previous_r_brace_type(TT::ElseRBrace);
                if self.format_tok.is(Kind::KwElse) {
                    keep_else_braces = keep_else_braces
                        || matches!(else_block_kind, IfStmtKind::IfOnly | IfStmtKind::IfElseIf);
                } else if followed_by_if
                    && if_l_brace.is_some_and(|if_l_brace| !if_l_brace.optional.get())
                {
                    keep_else_braces = true;
                    mark_optional_braces(else_left_brace);
                }
                self.add_unwrapped_line();
                self.line.level = old_level;
            } else if self.format_tok.is(Kind::KwIf) {
                let is_preceded_by_comment = self.tokens.previous_token().is(Kind::Comment);
                if is_preceded_by_comment {
                    self.add_unwrapped_line();
                    self.increase_level();
                }
                let mut too_deep = true;
                if remove_braces {
                    kind = IfStmtKind::IfElseIf;
                    too_deep = self.nested_too_deep.pop().unwrap_or(true);
                }
                else_left_brace = self.parse_if_then_else(None, keep_if_braces);
                if remove_braces {
                    self.nested_too_deep.push(too_deep);
                }
                if is_preceded_by_comment {
                    self.decrease_level();
                }
            } else {
                self.parse_unbraced_body(true);
            }
        } else {
            keep_if_braces = keep_if_braces || if_block_kind == IfStmtKind::IfElse;
            if needs_unwrapped_line {
                self.add_unwrapped_line();
            }
        }

        if !remove_braces {
            return None;
        }

        keep_else_braces =
            keep_else_braces || is_unmatched(else_left_brace) || self.is_nested_too_deep();

        self.nested_too_deep.pop();

        if !keep_if_braces && !keep_else_braces {
            mark_optional_braces(if_left_brace);
            mark_optional_braces(else_left_brace);
        } else if let Some(if_left_brace) = if_left_brace
            && let Some(if_right_brace) = if_left_brace.matching()
        {
            if_left_brace.matching_paren.set(None);
            if_right_brace.matching_paren.set(None);
        }

        if let Some(if_kind) = if_kind {
            *if_kind = kind;
        }

        if_left_brace
    }

    fn may_take_the_else(&self, depth: usize) -> bool {
        self.format_tok.is(Kind::KwElse) && self.nested_too_deep.len() > depth
    }

    fn has_an_if_for_the_else(&self, start: usize) -> bool {
        if self.format_tok.is_not(Kind::KwElse) {
            return false;
        }
        let body = self.all_tokens.get(start..self.tokens.position());
        let count = |kind| {
            let tokens = body.unwrap_or_default().iter();
            tokens.filter(|tok| tok.is(kind)).count()
        };
        count(Kind::KwIf) > count(Kind::KwElse)
    }

    fn is_nested_too_deep(&self) -> bool {
        self.nested_too_deep.last().copied().unwrap_or(false)
    }

    pub(super) fn parse_try_catch(&mut self) {
        self.next_token();
        let mut needs_unwrapped_line = false;
        let mut has_ctor_initializer = false;
        if self.format_tok.is(Kind::Colon) {
            let colon = self.format_tok;
            self.next_token();
            if self.format_tok.is(Kind::Identifier) {
                has_ctor_initializer = true;
                colon.set_finalized_type(TT::CtorInitializerColon);
            }
            while self.format_tok.is(Kind::Comma) {
                self.next_token();
            }
            while self.format_tok.is(Kind::Identifier) {
                self.next_token();
                if self.format_tok.is(Kind::LParen) {
                    self.parse_parens(TT::Unknown, false);
                } else if self.format_tok.is(Kind::LBrace) {
                    self.next_token();
                    self.parse_braced_list(false, false);
                }
                while self.format_tok.is(Kind::Comma) {
                    self.next_token();
                }
            }
        }

        self.keep_ancestor_braces();

        if self.format_tok.is(Kind::LBrace) {
            if has_ctor_initializer {
                self.format_tok.set_finalized_type(TT::FunctionLBrace);
            }
            needs_unwrapped_line = self.parse_try_block();
        } else if self.format_tok.is_not(Kind::KwCatch) {
            self.add_unwrapped_line();
            self.increase_level();
            self.parse_statement();
            self.decrease_level();
        }
        let mut seen_catch = false;
        loop {
            if self.format_tok.is(Kind::At) {
                self.next_token();
            }
            if self.format_tok.is_none_of((
                Kind::KwCatch,
                Kw::UuExcept,
                Kind::KwUuFinally,
                ObjC::Catch,
                ObjC::Finally,
            )) {
                break;
            }
            if self.format_tok.is(Kind::KwCatch) {
                seen_catch = true;
            }
            self.next_token();
            while self.format_tok.is_not(Kind::LBrace) {
                if self.format_tok.is(Kind::LParen) {
                    self.parse_parens(TT::Unknown, false);
                    continue;
                }
                if self
                    .format_tok
                    .is_one_of((Kind::Semi, Kind::RBrace, Kind::Eof))
                {
                    if self.style.remove_braces_llvm {
                        self.nested_too_deep.pop();
                    }
                    return;
                }
                self.next_token();
            }
            if seen_catch {
                self.format_tok
                    .set_finalized_type(TT::ControlStatementLBrace);
                seen_catch = false;
            }
            self.line.must_be_declaration = false;
            needs_unwrapped_line = self.parse_try_block();
        }

        if self.style.remove_braces_llvm {
            self.nested_too_deep.pop();
        }

        if needs_unwrapped_line {
            self.add_unwrapped_line();
        }
    }

    fn parse_try_block(&mut self) -> bool {
        let old_level = self.enter_compound_statement();
        self.parse_plain_block();
        let before_catch = self.style.brace_wrapping.before_catch;
        if before_catch {
            self.add_unwrapped_line();
        }
        self.line.level = old_level;
        !before_catch
    }

    fn parse_namespace_or_export_block(&mut self, add_levels: u32) {
        let manage_whitesmiths_braces =
            add_levels == 0 && self.style.break_before_braces == BraceBreakingStyle::Whitesmiths;
        if manage_whitesmiths_braces {
            self.increase_level();
        }
        self.parse_block(
            true,
            add_levels,
            true,
            true,
            None,
            manage_whitesmiths_braces,
        );
        if add_levels > 0 {
            self.add_unwrapped_line();
        } else {
            self.add_unwrapped_line_keeping_level();
        }
        if manage_whitesmiths_braces {
            self.decrease_level();
        }
    }

    pub(super) fn parse_namespace(&mut self) {
        let initial_token = self.format_tok;
        self.next_token();
        if initial_token.is(TT::NamespaceMacro) {
            self.parse_parens(TT::Unknown, false);
        } else {
            while self.format_tok.is_one_of((
                Kind::Identifier,
                Kind::Coloncolon,
                Kind::KwInline,
                Kind::LSquare,
                Kind::Period,
                Kind::LParen,
            )) {
                if self.format_tok.is(Kind::LSquare) {
                    self.parse_square(false);
                } else if self.format_tok.is(Kind::LParen) {
                    self.parse_parens(TT::Unknown, false);
                } else {
                    self.next_token();
                }
            }
        }
        if self.format_tok.is(Kind::LBrace) {
            self.format_tok.set_finalized_type(TT::NamespaceLBrace);
            if should_break_before_brace(
                self.style,
                initial_token,
                self.tokens.peek_next_token().is(Kind::RBrace),
            ) {
                self.add_unwrapped_line();
            }
            let is_indented = match self.style.namespace_indentation {
                NamespaceIndentationKind::All => true,
                NamespaceIndentationKind::Inner => self.declaration_scopes.len() > 1,
                NamespaceIndentationKind::None => false,
            };
            self.parse_namespace_or_export_block(u32::from(is_indented));
        }
    }

    pub(super) fn parse_cpp_export_block(&mut self) {
        self.parse_namespace_or_export_block(u32::from(self.style.indent_export_block));
    }

    fn parse_loop_body(&mut self, keep_braces: bool, wrap_right_brace: bool) {
        self.keep_ancestor_braces();
        let depth = self.nested_too_deep.len();

        if self.format_tok.is(Kind::LBrace) {
            self.format_tok
                .set_finalized_type(TT::ControlStatementLBrace);
            let left_brace = self.format_tok;
            let start = self.tokens.position();
            let old_level = self.enter_compound_statement();
            self.parse_block(false, 1, true, keep_braces, None, false);
            self.set_previous_r_brace_type(TT::ControlStatementRBrace);
            if !keep_braces
                && !self.is_nested_too_deep()
                && !self.may_take_the_else(depth)
                && !self.has_an_if_for_the_else(start)
            {
                mark_optional_braces(Some(left_brace));
            }
            if wrap_right_brace {
                self.add_unwrapped_line();
            }
            self.line.level = old_level;
        } else {
            self.parse_unbraced_body(false);
        }

        if !keep_braces {
            self.nested_too_deep.pop();
        }
    }

    pub(super) fn parse_for_or_while_loop(&mut self) {
        let keep_braces = !self.style.remove_braces_llvm
            || self.format_tok.is_none_of((Kind::KwFor, Kind::KwWhile));

        self.next_token();
        if self.is_cpp && self.format_tok.is(Kind::KwCoAwait) {
            self.next_token();
        }
        let may_change_braces = self.style.insert_braces || self.style.remove_braces_llvm;
        if may_change_braces
            && self.format_tok.is(Kind::Identifier)
            && self.tokens.peek_next_token().is(Kind::LParen)
        {
            self.next_token();
        }
        if self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }

        if self.style.allow_short_loops_on_a_single_line
            && self.format_tok.is(Kind::Semi)
            && self.tokens.previous_token().is(Kind::RParen)
        {
            self.next_token();
            self.add_unwrapped_line();
            return;
        }

        self.handle_attributes();
        self.parse_loop_body(keep_braces, true);
    }

    pub(super) fn parse_do_while(&mut self) {
        self.next_token();

        self.parse_loop_body(true, self.style.brace_wrapping.before_while);

        if self.format_tok.is_not(Kind::KwWhile) {
            self.add_unwrapped_line();
            return;
        }

        self.format_tok.set_finalized_type(TT::DoWhile);

        if self.style.break_before_braces == BraceBreakingStyle::Whitesmiths {
            self.increase_level();
        }

        self.next_token();
        self.parse_statement();
    }

    pub(super) fn parse_label(&mut self, is_goto_label: bool) {
        self.next_token();

        let indent_goto_label = self.style.indent_goto_labels;
        let old_line_level = self.line.level;

        if is_goto_label && indent_goto_label == IndentGotoLabelStyle::NoIndent {
            self.line.level = 0;
        }

        if (!is_goto_label || indent_goto_label == IndentGotoLabelStyle::OuterIndent)
            && (old_line_level > 1 || (!self.line.in_pp_directive && old_line_level > 0))
        {
            self.decrease_level();
        }

        if !is_goto_label
            && !self.style.indent_case_blocks
            && self.comments_before_next_token.is_empty()
            && self.format_tok.is(Kind::LBrace)
        {
            let brace_wrapping = &self.style.brace_wrapping;
            let old_level = self.enter_braces(
                brace_wrapping.after_case_label,
                brace_wrapping.indent_braces,
            );
            self.parse_plain_block();
            if self.format_tok.is(Kind::KwBreak) {
                if brace_wrapping.after_control_statement
                    == BraceWrappingAfterControlStatementStyle::Always
                {
                    self.add_unwrapped_line();
                    if self.style.break_before_braces == BraceBreakingStyle::Whitesmiths {
                        self.increase_level();
                    }
                }
                self.parse_statement();
            }
            self.add_unwrapped_line();
            self.line.level = old_level;
        } else {
            if self.format_tok.is(Kind::Semi) {
                self.next_token();
            }
            self.add_unwrapped_line();
        }

        self.line.level = old_line_level;

        if self.format_tok.is_not(Kind::LBrace) {
            self.parse_statement();
            self.add_unwrapped_line();
        }
    }

    pub(super) fn parse_case_label(&mut self) {
        loop {
            self.next_token();
            if self.format_tok.is(Kind::Colon) {
                self.format_tok.set_finalized_type(TT::CaseLabelColon);
                break;
            }
            if self.eof() {
                break;
            }
        }
        self.parse_label(false);
    }

    pub(super) fn parse_switch(&mut self) {
        self.next_token();
        if self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }

        self.keep_ancestor_braces();

        if self.format_tok.is(Kind::LBrace) {
            let old_level = self.enter_compound_statement();
            self.format_tok
                .set_finalized_type(TT::ControlStatementLBrace);
            self.parse_plain_block();
            self.set_previous_r_brace_type(TT::ControlStatementRBrace);
            self.add_unwrapped_line();
            self.line.level = old_level;
        } else {
            self.add_unwrapped_line();
            self.increase_level();
            self.parse_statement();
            self.decrease_level();
        }

        if self.style.remove_braces_llvm {
            self.nested_too_deep.pop();
        }
    }

    pub(super) fn parse_access_specifier(&mut self) {
        self.next_token();
        if self.format_tok.is_one_of((Kw::Slots, Kw::Qslots)) {
            self.next_token();
        }
        if self.format_tok.is(Kind::Colon) {
            self.next_token();
        }
        self.add_unwrapped_line();
    }
}
