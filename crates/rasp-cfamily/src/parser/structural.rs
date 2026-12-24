/*! Structural elements, ported from `clang/lib/Format/UnwrappedLineParser.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::budget::{is_spent, is_too_deep_to_parse};
use crate::kinds::{Kind, Kw, ObjC, TT};
use crate::style::{BraceWrappingAfterControlStatementStyle, IndentExternBlockStyle, LanguageKind};
use crate::token::{BlockKind, FormatToken, OptTok, Tok};

use super::{IfStmtKind, UnwrappedLineParser, has_lowercase};

fn token_can_start_new_line(tok: &FormatToken<'_>) -> bool {
    tok.is_none_of((
        Kind::Semi,
        Kind::LBrace,
        Kind::Period,
        Kind::Periodstar,
        Kind::Arrow,
        Kind::Arrowstar,
        Kind::Less,
        Kind::Greater,
        Kind::Slash,
        Kind::Percent,
        Kind::Lessless,
        Kind::Greatergreater,
        Kind::Equal,
        Kind::Plusequal,
        Kind::Minusequal,
        Kind::Starequal,
        Kind::Slashequal,
        Kind::Percentequal,
        Kind::Ampequal,
        Kind::Pipeequal,
        Kind::Caretequal,
        Kind::Greatergreaterequal,
        Kind::Lesslessequal,
        Kind::Colon,
        Kind::KwNoexcept,
    ))
}

fn is_c78_type(tok: &FormatToken<'_>) -> bool {
    tok.is_one_of((
        Kind::KwChar,
        Kind::KwShort,
        Kind::KwInt,
        Kind::KwLong,
        Kind::KwUnsigned,
        Kind::KwFloat,
        Kind::KwDouble,
        Kind::Identifier,
    ))
}

fn is_c78_parameter_decl(
    tok: &FormatToken<'_>,
    next: &FormatToken<'_>,
    func_name: &FormatToken<'_>,
) -> bool {
    if func_name.is_not(Kind::Identifier) {
        return false;
    }
    if !func_name
        .prev()
        .is_some_and(|previous| previous.is(Kind::Star) || is_c78_type(previous))
    {
        return false;
    }
    if !is_c78_type(tok) && tok.is_none_of((Kind::KwRegister, Kind::KwStruct, Kind::KwUnion)) {
        return false;
    }
    if next.is_not(Kind::Star) && !next.has_ident.get() {
        return false;
    }
    let Some(r_paren) = tok.prev().filter(|tok| tok.is(Kind::RParen)) else {
        return false;
    };
    let Some(name) = r_paren.prev().filter(|tok| tok.is(Kind::Identifier)) else {
        return false;
    };
    name.prev().is((Kind::LParen, Kind::Comma))
}

impl<'a> UnwrappedLineParser<'a, '_> {
    pub(super) fn parse_statement(&mut self) {
        self.parse_structural_element(None, None, None, None, None);
    }

    pub(super) fn parse_structural_element(
        &mut self,
        opening_brace: Option<Tok<'a>>,
        if_kind: Option<&mut IfStmtKind>,
        if_left_brace: Option<&mut Option<Tok<'a>>>,
        has_do_while: Option<&mut bool>,
        has_label: Option<&mut bool>,
    ) {
        if is_spent() || is_too_deep_to_parse() {
            self.next_token();
            return;
        }
        if self.is_cpp {
            while self.format_tok.is(Kind::LSquare) && self.handle_cpp_attributes() {}
        }

        if self.format_tok.is_access_specifier_keyword() {
            self.parse_access_specifier();
            return;
        }
        let is_finished = match self.format_tok.kind.get() {
            Kind::KwAsm => {
                self.parse_inline_asm();
                if self.format_tok.is(Kind::Semi) && self.tokens.previous_token().is(Kind::RBrace) {
                    self.swallowed_semicolons = self.swallowed_semicolons.wrapping_add(1);
                }
                false
            }
            Kind::KwNamespace => {
                self.parse_namespace();
                true
            }
            Kind::KwIf => {
                let l_brace = self.parse_if_then_else(if_kind, false);
                if let Some(if_left_brace) = if_left_brace {
                    *if_left_brace = l_brace;
                }
                true
            }
            Kind::KwFor | Kind::KwWhile => {
                self.parse_for_or_while_loop();
                true
            }
            Kind::KwDo => {
                self.parse_do_while();
                if let Some(has_do_while) = has_do_while {
                    *has_do_while = true;
                }
                true
            }
            Kind::KwSwitch => {
                self.parse_switch();
                true
            }
            Kind::KwDefault => self.parse_leading_default(),
            Kind::KwCase => {
                if self.style.language == LanguageKind::Proto {
                    self.next_token();
                } else {
                    self.parse_case_label();
                }
                true
            }
            Kind::KwGoto => {
                self.next_token();
                if self.format_tok.is(Kind::KwCase) {
                    self.next_token();
                }
                false
            }
            Kind::KwTry | Kind::KwUuTry => {
                self.parse_try_catch();
                true
            }
            Kind::KwExtern => self.parse_leading_extern(),
            Kind::KwExport => self.is_cpp && self.parse_leading_export(),
            Kind::KwInline => {
                self.next_token();
                let is_namespace = self.format_tok.is(Kind::KwNamespace);
                if is_namespace {
                    self.parse_namespace();
                }
                is_namespace
            }
            Kind::Identifier => self.parse_leading_identifier(has_label),
            _ => false,
        };
        if !is_finished {
            self.parse_rest_of_element(opening_brace);
        }
    }

    fn parse_inline_asm(&mut self) {
        self.next_token();
        while self
            .format_tok
            .is_one_of((Kind::KwVolatile, Kind::KwInline, Kind::KwGoto))
        {
            self.next_token();
        }
        if self.format_tok.is(Kind::LParen) {
            self.format_tok.set_finalized_type(TT::InlineASMParen);
            return;
        }
        if self.format_tok.is_not(Kind::LBrace) {
            return;
        }
        self.format_tok.set_finalized_type(TT::InlineASMBrace);
        let open_tok = self.format_tok;
        let mut nest_level = 0;
        self.next_token();
        while !self.eof() {
            if self.format_tok.is(Kind::LBrace) {
                nest_level += 1;
            } else if self.format_tok.is(Kind::RBrace) {
                nest_level -= 1;
                if nest_level < 1 {
                    self.format_tok.set_finalized_type(open_tok.get_type());
                    self.next_token();
                    self.add_unwrapped_line();
                    break;
                }
            }
            self.format_tok.finalized.set(true);
            self.next_token();
        }
    }

    fn parse_leading_default(&mut self) -> bool {
        let default = self.format_tok;
        self.next_token();
        if self.format_tok.is(Kind::Colon) {
            self.format_tok.set_finalized_type(TT::CaseLabelColon);
            self.parse_label(false);
            return true;
        }
        if self.format_tok.is(Kind::Arrow) {
            self.format_tok.set_finalized_type(TT::CaseLabelArrow);
            default.set_finalized_type(TT::SwitchExpressionLabel);
            self.parse_label(false);
            return true;
        }
        false
    }

    fn parse_leading_extern(&mut self) -> bool {
        self.next_token();
        if self.format_tok.is_not(Kind::StringLiteral) {
            return false;
        }
        self.next_token();
        if self.format_tok.is_not(Kind::LBrace) {
            return false;
        }
        let after_extern_block = self.style.brace_wrapping.after_extern_block;
        if after_extern_block {
            self.add_unwrapped_line();
        }
        let is_indented = match self.style.indent_extern_block {
            IndentExternBlockStyle::Indent => true,
            IndentExternBlockStyle::AfterExternBlock => after_extern_block,
            IndentExternBlockStyle::NoIndent => false,
        };
        self.parse_block(true, u32::from(is_indented), true, true, None, false);
        self.add_unwrapped_line();
        true
    }

    fn parse_leading_export(&mut self) -> bool {
        self.next_token();
        if self.format_tok.is(Kind::KwNamespace) {
            self.parse_namespace();
            return true;
        }
        if self.format_tok.is(Kind::LBrace) {
            self.parse_cpp_export_block();
            return true;
        }
        (self.format_tok.is(Kw::Module) && self.parse_module_decl())
            || (self.format_tok.is(Kw::Import) && self.parse_import_decl())
    }

    fn parse_leading_identifier(&mut self, has_label: Option<&mut bool>) -> bool {
        if self.format_tok.is(TT::ForEachMacro) {
            self.parse_for_or_while_loop();
            return true;
        }
        if self.format_tok.is(TT::MacroBlockBegin) {
            self.parse_block(false, 1, false, true, None, false);
            return true;
        }
        if self.format_tok.is(Kw::Import) {
            if self.is_cpp && self.parse_import_decl() {
                return true;
            }
            if self.style.language == LanguageKind::Proto {
                self.next_token();
                if self.format_tok.is(Kind::KwPublic) {
                    self.next_token();
                }
                if self.format_tok.is_not(Kind::StringLiteral) {
                    return true;
                }
                self.next_token();
                if self.format_tok.is(Kind::Semi) {
                    self.next_token();
                }
                self.add_unwrapped_line();
                return true;
            }
        }
        if self.is_cpp {
            if self.format_tok.is(Kw::Module) && self.parse_module_decl() {
                return true;
            }
            if self
                .format_tok
                .is_one_of((Kw::Signals, Kw::Qsignals, Kw::Slots, Kw::Qslots))
            {
                self.next_token();
                if self.format_tok.is(Kind::Colon) {
                    self.next_token();
                    self.add_unwrapped_line();
                    return true;
                }
            }
            if self.format_tok.is(TT::StatementMacro) {
                self.parse_statement_macro();
                return true;
            }
            if self.format_tok.is(TT::NamespaceMacro) {
                self.parse_namespace();
                return true;
            }
        }
        if self.tokens.peek_next_token().is(Kind::Colon) && !self.line.must_be_declaration {
            self.next_token();
            if !self.line.in_macro_body || self.current_lines().len() > 1 {
                if let Some(first) = self.line.tokens.first() {
                    first.tok.must_break_before.set(true);
                }
            }
            self.format_tok.set_finalized_type(TT::GotoLabelColon);
            self.parse_label(true);
            if let Some(has_label) = has_label {
                *has_label = true;
            }
            return true;
        }
        false
    }

    fn parse_rest_of_element(&mut self, opening_brace: Option<Tok<'a>>) {
        let mut seen_equal = false;
        let in_requires_expression =
            opening_brace.is((TT::RequiresExpressionLBrace, TT::CompoundRequirementLBrace));
        while !self.eof() {
            let previous = self.format_tok.prev();
            match self.format_tok.kind.get() {
                Kind::At => {
                    self.next_token();
                    if self.format_tok.is(Kind::LBrace) {
                        self.next_token();
                        self.parse_braced_list(false, false);
                    } else if self.parse_objc_directive() {
                        return;
                    }
                }
                Kind::KwRequires => {
                    if !self.is_cpp {
                        self.next_token();
                    } else if self.parse_requires(seen_equal) {
                        return;
                    }
                }
                Kind::KwEnum => {
                    if previous.is((Kind::Less, Kind::Arrow, Kind::Comma)) {
                        self.next_token();
                    } else if self.parse_enum() && !self.is_cpp {
                        self.add_unwrapped_line();
                        return;
                    }
                }
                Kind::KwTypedef => {
                    self.next_token();
                    if self.format_tok.is_one_of((
                        Kw::NsEnum,
                        Kw::NsOptions,
                        Kw::CfEnum,
                        Kw::CfOptions,
                        Kw::CfClosedEnum,
                        Kw::NsClosedEnum,
                    )) {
                        self.parse_enum();
                    }
                }
                Kind::KwClass | Kind::KwStruct | Kind::KwUnion => self.parse_record(),
                Kind::KwDecltype => {
                    self.next_token();
                    if self.format_tok.is(Kind::LParen) {
                        self.parse_parens(TT::Unknown, false);
                        if self.format_tok.prev().is_some_and(|previous| {
                            previous.ends_sequence((Kind::RParen, Kind::KwAuto, Kind::LParen))
                        }) {
                            self.line.seen_decltype_auto = true;
                        }
                    }
                }
                Kind::Semi => {
                    self.next_token();
                    self.add_unwrapped_line();
                    return;
                }
                Kind::RBrace => {
                    self.add_unwrapped_line();
                    return;
                }
                Kind::LParen => {
                    self.parse_parens(TT::Unknown, false);
                    if opening_brace.is_none()
                        && self.is_cpp
                        && !self.eof()
                        && let Some(previous) = previous
                        && is_c78_parameter_decl(
                            self.format_tok,
                            self.tokens.peek_next_non_comment(),
                            previous,
                        )
                    {
                        self.add_unwrapped_line();
                        return;
                    }
                }
                Kind::KwOperator => {
                    self.next_token();
                    if self.format_tok.is_binary_operator() {
                        self.next_token();
                    }
                }
                Kind::Caret => self.parse_caret(),
                Kind::LBrace => {
                    if in_requires_expression {
                        self.format_tok.set_finalized_type(TT::BracedListLBrace);
                    }
                    if !self.try_to_parse_braced_list() {
                        let is_inside_decltype_auto = self.is_decltype_auto_function;
                        self.is_decltype_auto_function |= self.line.seen_decltype_auto;
                        if self.style.brace_wrapping.after_function {
                            self.add_unwrapped_line();
                        }
                        if previous.is_none_or_not(TT::TypeDeclarationParen) {
                            self.format_tok.set_finalized_type(TT::FunctionLBrace);
                        }
                        self.parse_plain_block();
                        self.is_decltype_auto_function = is_inside_decltype_auto;
                        self.add_unwrapped_line();
                        return;
                    }
                }
                Kind::KwTry => {
                    if self.style.brace_wrapping.after_function {
                        self.add_unwrapped_line();
                    }
                    self.parse_try_catch();
                    return;
                }
                Kind::Identifier => {
                    if self.parse_element_identifier() {
                        return;
                    }
                }
                Kind::Equal => {
                    seen_equal = true;
                    self.next_token();
                    if self.format_tok.is(Kind::LBrace) {
                        self.format_tok.block_kind.set(BlockKind::BracedInit);
                        self.next_token();
                        self.parse_braced_list(false, false);
                    } else if self.style.language == LanguageKind::Proto
                        && self.format_tok.is(Kind::Less)
                    {
                        self.next_token();
                        self.parse_braced_list(true, false);
                    }
                }
                Kind::LSquare => self.parse_square(false),
                Kind::KwCase => {
                    if self.style.language == LanguageKind::Proto {
                        self.next_token();
                        return;
                    }
                    self.parse_case_label();
                }
                Kind::Greater => {
                    let greater = self.format_tok;
                    self.next_token();
                    if self.format_tok.is(Kind::LBrace) {
                        self.format_tok
                            .prev()
                            .unwrap_or(greater)
                            .set_finalized_type(TT::TemplateCloser);
                    }
                }
                _ => self.next_token(),
            }
        }
    }

    fn parse_objc_directive(&mut self) -> bool {
        match self.format_tok.word.get().objc {
            ObjC::Public | ObjC::Protected | ObjC::Package | ObjC::Private => {
                self.parse_access_specifier();
                true
            }
            ObjC::Interface | ObjC::Implementation => {
                self.parse_objc_interface_or_implementation();
                true
            }
            ObjC::Protocol => self.parse_objc_protocol(),
            ObjC::End => true,
            ObjC::Optional | ObjC::Required => {
                self.next_token();
                self.add_unwrapped_line();
                true
            }
            objc @ (ObjC::Autoreleasepool | ObjC::Synchronized) => {
                self.next_token();
                if objc == ObjC::Synchronized && self.format_tok.is(Kind::LParen) {
                    self.parse_parens(TT::Unknown, false);
                }
                if self.format_tok.is(Kind::LBrace) {
                    if self.style.brace_wrapping.after_control_statement
                        == BraceWrappingAfterControlStatementStyle::Always
                    {
                        self.add_unwrapped_line();
                    }
                    self.parse_plain_block();
                }
                self.add_unwrapped_line();
                true
            }
            ObjC::Try => {
                self.parse_try_catch();
                true
            }
            _ => false,
        }
    }

    fn parse_caret(&mut self) {
        let previous = self.format_tok.previous_non_comment();
        self.next_token();
        if previous.is(Kind::Identifier) {
            return;
        }
        if self.format_tok.kind.get().is_any_identifier()
            || self.format_tok.is_type_name(&self.lang)
        {
            self.next_token();
            while self.format_tok.is(Kind::Star) {
                self.next_token();
            }
        }
        if self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }
        if self.format_tok.is(Kind::LBrace) {
            self.parse_child_block();
        }
    }

    fn parse_element_identifier(&mut self) -> bool {
        if self.format_tok.is(TT::MacroBlockEnd) {
            self.add_unwrapped_line();
            return true;
        }
        if !self.is_cpp && self.format_tok.is(Kw::Interface) {
            self.parse_record();
            return false;
        }
        if self.is_cpp && self.format_tok.is(TT::StatementMacro) {
            self.parse_statement_macro();
            return true;
        }

        let previous_token = self.format_tok;
        self.next_token();
        if !self.has_one_token_so_far() {
            return false;
        }

        let function_like = self.format_tok.is(Kind::LParen);
        if function_like {
            self.parse_parens(TT::Unknown, false);
        }
        let followed_by_newline = self
            .comments_before_next_token
            .first()
            .unwrap_or(&self.format_tok)
            .newlines_before
            .get()
            > 0;
        if followed_by_newline
            && (previous_token.text.get().len() >= 5
                || (function_like && self.format_tok.is_not(Kind::LParen)))
            && token_can_start_new_line(self.format_tok)
            && !has_lowercase(previous_token)
        {
            if previous_token.is_not(TT::UntouchableMacroFunc) {
                previous_token.set_finalized_type(TT::FunctionLikeOrFreestandingMacro);
            }
            self.add_unwrapped_line();
            return true;
        }
        false
    }

    fn has_one_token_so_far(&self) -> bool {
        self.line
            .tokens
            .iter()
            .position(|node| node.tok.is_not(Kind::Comment))
            .is_some_and(|index| index + 1 == self.line.tokens.len())
    }

    fn parse_statement_macro(&mut self) {
        self.next_token();
        if self.format_tok.is(Kind::LParen) {
            self.parse_parens(TT::Unknown, false);
        }
        if self.format_tok.is(Kind::Semi) {
            self.next_token();
        }
        self.add_unwrapped_line();
    }
}
