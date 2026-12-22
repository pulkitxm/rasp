use super::expressions::{ExprFlavor, PatternContext};
use super::look::{Look, LoopProgress};
use super::modifiers::{DECLARATION_MODIFIERS, can_have_parenthesized_argument};
use super::recovery::TokenPrecedence;
use super::{PResult, Parser, TokenSpec, has_trailing_trivia};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

const PURE_DECLARATION_KEYWORDS: [Keyword; 16] = [
    Keyword::Actor,
    Keyword::Macro,
    Keyword::Associatedtype,
    Keyword::Case,
    Keyword::Class,
    Keyword::Deinit,
    Keyword::Enum,
    Keyword::Extension,
    Keyword::Func,
    Keyword::Import,
    Keyword::Init,
    Keyword::Operator,
    Keyword::Precedencegroup,
    Keyword::Protocol,
    Keyword::Struct,
    Keyword::Subscript,
];

const BINDING_SPECIFIERS: [Keyword; 4] = [
    Keyword::Let,
    Keyword::Var,
    Keyword::Inout,
    Keyword::UBorrowing,
];

const DECLARATION_KEYWORDS: ([Keyword; 16], Keyword, TokenKind, [Keyword; 4]) = (
    PURE_DECLARATION_KEYWORDS,
    Keyword::Typealias,
    TokenKind::Pound,
    BINDING_SPECIFIERS,
);

const CONTEXTUAL_DECL_KEYWORDS: [Keyword; 26] = [
    Keyword::UuConsuming,
    Keyword::UCompilerInitialized,
    Keyword::UConst,
    Keyword::ULocal,
    Keyword::Actor,
    Keyword::Async,
    Keyword::Convenience,
    Keyword::Distributed,
    Keyword::Dynamic,
    Keyword::Final,
    Keyword::Indirect,
    Keyword::Infix,
    Keyword::Isolated,
    Keyword::Lazy,
    Keyword::Mutating,
    Keyword::Nonisolated,
    Keyword::Nonmutating,
    Keyword::Package,
    Keyword::Open,
    Keyword::Optional,
    Keyword::Override,
    Keyword::Postfix,
    Keyword::Prefix,
    Keyword::Required,
    Keyword::Unowned,
    Keyword::Weak,
];

const IMPORT_KINDS: [Keyword; 9] = [
    Keyword::Typealias,
    Keyword::Struct,
    Keyword::Class,
    Keyword::Enum,
    Keyword::Protocol,
    Keyword::Var,
    Keyword::Let,
    Keyword::Func,
    Keyword::Inout,
];

const OPERATOR_KINDS: [TokenKind; 3] = [
    TokenKind::BinaryOperator,
    TokenKind::PostfixOperator,
    TokenKind::PrefixOperator,
];

#[derive(Clone, Copy)]
pub(super) struct DeclAttributes<'a> {
    pub attributes: Raw<'a>,
    pub modifiers: Raw<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeclarationParseContext {
    TopLevelOrCodeBlock,
    MemberDeclList,
    ArgumentList,
}

impl DeclarationParseContext {
    pub(super) const fn requires_decl(self) -> bool {
        !matches!(self, Self::TopLevelOrCodeBlock)
    }

    const fn recovery_precedence(self) -> TokenPrecedence {
        match self {
            Self::TopLevelOrCodeBlock => TokenPrecedence::IdentifierLike,
            Self::MemberDeclList => TokenPrecedence::ClosingBrace,
            Self::ArgumentList => TokenPrecedence::WeakBracketed,
        }
    }
}

impl Look<'_> {
    pub(super) fn at_start_of_declaration(
        &self,
        allow_init_decl: bool,
        requires_decl: bool,
    ) -> bool {
        let mut lookahead = self.lookahead();
        let (has_attribute, has_modifier) = lookahead.skip_attributes_and_modifiers();
        if has_attribute {
            if lookahead.at([
                TokenKind::RightBrace,
                TokenKind::EndOfFile,
                TokenKind::PoundEndif,
            ]) {
                return true;
            }
            if lookahead.at(TokenKind::StringQuote) {
                return false;
            }
        }
        let Some(introducer) = lookahead.find(DECLARATION_KEYWORDS) else {
            return lookahead.at_start_of_declaration_without_introducer(
                allow_init_decl,
                requires_decl,
                has_attribute || has_modifier,
            );
        };
        match introducer.keyword {
            Some(Keyword::Actor) => lookahead.at_start_of_actor(allow_init_decl, requires_decl),
            Some(Keyword::Case) => requires_decl,
            Some(Keyword::Init) => allow_init_decl,
            Some(Keyword::Macro) => lookahead.peek_at(TokenKind::Identifier),
            None => has_attribute || has_modifier || requires_decl,
            Some(_) => true,
        }
    }

    fn at_start_of_declaration_without_introducer(
        mut self,
        allow_init_decl: bool,
        requires_decl: bool,
        has_attribute_or_modifier: bool,
    ) -> bool {
        if self.skip_if(CONTEXTUAL_DECL_KEYWORDS) {
            return self.at_start_of_declaration(allow_init_decl, requires_decl);
        }
        if requires_decl
            && (has_attribute_or_modifier
                || self.at_function_declaration_without_func_keyword()
                || self.at_binding_declaration_without_var_keyword()
                || self.current.is_editor_placeholder())
        {
            return true;
        }
        self.at(Keyword::Try) && self.peek_at(BINDING_SPECIFIERS)
    }

    fn skip_attributes_and_modifiers(&mut self) -> (bool, bool) {
        let mut has_attribute = false;
        loop {
            if self.at(TokenKind::AtSign) {
                self.consume_attribute_list();
            } else if self.at_if_config_of_attributes() {
                self.consume_if_config_of_attributes();
            } else {
                break;
            }
            has_attribute = true;
        }
        (has_attribute, self.skip_modifiers())
    }

    fn skip_modifiers(&mut self) -> bool {
        let mut has_modifier = false;
        while let Some(modifier) = self
            .find(DECLARATION_MODIFIERS)
            .and_then(|spec| spec.keyword)
            .filter(|modifier| *modifier != Keyword::Class)
        {
            has_modifier = true;
            self.skip_token();
            if modifier != Keyword::Open
                && self.at(TokenKind::LeftParen)
                && can_have_parenthesized_argument(modifier)
            {
                self.skip_token();
                self.consume_to(TokenKind::RightParen);
            }
        }
        has_modifier
    }

    fn at_start_of_actor(&self, allow_init_decl: bool, requires_decl: bool) -> bool {
        if self.peek_at(TokenKind::Identifier) {
            return true;
        }
        let mut lookahead = self.lookahead();
        loop {
            lookahead.skip_token();
            if !lookahead.at_start_of_declaration(allow_init_decl, requires_decl) {
                return lookahead.at(TokenKind::Identifier);
            }
        }
    }

    fn at_binding_declaration_without_var_keyword(&self) -> bool {
        if self.at([TokenKind::Identifier, TokenKind::Wildcard])
            && self.peek_at([TokenKind::Colon, TokenKind::Equal, TokenKind::Comma])
        {
            return true;
        }
        if !self.at(TokenKind::LeftParen)
            || !self.peek_at([TokenKind::Identifier, TokenKind::Wildcard])
        {
            return false;
        }
        let mut lookahead = self.lookahead();
        lookahead.skip_single();
        lookahead.at([TokenKind::Colon, TokenKind::Equal])
    }

    fn at_function_declaration_without_func_keyword(&self) -> bool {
        let is_operator = self.at(OPERATOR_KINDS);
        if !is_operator && !self.at(TokenKind::Identifier) {
            return false;
        }
        self.peek_at(TokenKind::LeftParen)
            || self.peek().text().starts_with('<')
            || (is_operator
                && self.current.text().ends_with('<')
                && self.peek_at(TokenKind::Identifier))
    }
}

impl<'a> Parser<'a> {
    pub(super) fn parse_declaration(
        &mut self,
        context: DeclarationParseContext,
    ) -> PResult<Raw<'a>> {
        let attrs = DeclAttributes {
            attributes: self.parse_attribute_list()?,
            modifiers: self.parse_decl_modifier_list()?,
        };
        match self.find(DECLARATION_KEYWORDS) {
            Some(introducer) => self.parse_introduced_declaration(introducer, attrs, context),
            None => self.parse_missing_declaration(attrs, context),
        }
    }

    fn parse_introduced_declaration(
        &mut self,
        introducer: TokenSpec,
        attrs: DeclAttributes<'a>,
        context: DeclarationParseContext,
    ) -> PResult<Raw<'a>> {
        let Some(keyword) = introducer.keyword else {
            return self.parse_macro_expansion_declaration(attrs);
        };
        match keyword {
            Keyword::Import => self.parse_import_declaration(attrs),
            Keyword::Class => self.parse_nominal_type_declaration(SyntaxKind::ClassDecl, attrs),
            Keyword::Enum => self.parse_nominal_type_declaration(SyntaxKind::EnumDecl, attrs),
            Keyword::Struct => self.parse_nominal_type_declaration(SyntaxKind::StructDecl, attrs),
            Keyword::Protocol => {
                self.parse_nominal_type_declaration(SyntaxKind::ProtocolDecl, attrs)
            }
            Keyword::Actor => self.parse_nominal_type_declaration(SyntaxKind::ActorDecl, attrs),
            Keyword::Case => self.parse_enum_case_declaration(attrs),
            Keyword::Associatedtype => self.parse_associated_type_declaration(attrs),
            Keyword::Typealias => self.parse_typealias_declaration(attrs),
            Keyword::Extension => self.parse_extension_declaration(attrs),
            Keyword::Func => self.parse_func_declaration(attrs),
            Keyword::Subscript => self.parse_subscript_declaration(attrs),
            Keyword::Init => self.parse_initializer_declaration(attrs),
            Keyword::Deinit => self.parse_deinitializer_declaration(attrs),
            Keyword::Operator => self.parse_operator_declaration(attrs),
            Keyword::Precedencegroup => self.parse_precedence_group_declaration(attrs),
            Keyword::Macro => self.parse_macro_declaration(attrs),
            _ => self.parse_binding_declaration(attrs, context),
        }
    }

    fn parse_missing_declaration(
        &mut self,
        attrs: DeclAttributes<'a>,
        context: DeclarationParseContext,
    ) -> PResult<Raw<'a>> {
        if !context.requires_decl()
            || !self.current.is_editor_placeholder()
            || self.at_function_declaration_without_func_keyword()
            || self.at_binding_declaration_without_var_keyword()
            || self.can_recover_past_tokens(DECLARATION_KEYWORDS, context.recovery_precedence())
        {
            return self.expected("declaration");
        }
        let placeholder = self.parse_any_identifier()?;
        Ok(self.layout(
            SyntaxKind::MissingDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(placeholder),
            ],
        ))
    }

    fn parse_import_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let import_keyword = self.consume_keyword();
        let import_kind = self.consume_if(IMPORT_KINDS);
        let path = self.parse_import_path(import_kind.is_some())?;
        Ok(self.layout(
            SyntaxKind::ImportDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(import_keyword),
                import_kind,
                Some(path),
            ],
        ))
    }

    fn parse_import_path(&mut self, has_import_kind: bool) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        if has_import_kind && let Some(selector) = self.parse_module_selector_if_present()? {
            let name = self.parse_any_identifier()?;
            elements.push(self.layout(SyntaxKind::ImportPathComponent, selector.children()));
            elements.push(self.layout(SyntaxKind::ImportPathComponent, &[Some(name), None]));
            return Ok(self.collection(SyntaxKind::ImportPathComponentList, &elements));
        }
        let mut progress = LoopProgress::default();
        loop {
            let name = self.parse_any_identifier()?;
            let trailing_period = self.consume_if(TokenKind::Period);
            if trailing_period.is_none() && self.at(TokenKind::ColonColon) {
                return self.expected("'.' in import");
            }
            elements.push(self.layout(
                SyntaxKind::ImportPathComponent,
                &[Some(name), trailing_period],
            ));
            if trailing_period.is_none() || !self.has_progressed(&mut progress) {
                break;
            }
        }
        Ok(self.collection(SyntaxKind::ImportPathComponentList, &elements))
    }

    fn parse_extension_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let extension_keyword = self.consume_keyword();
        let extended_type = self.parse_type()?;
        let inheritance_clause = self.parse_optional_inheritance()?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        let member_block = self.parse_member_block()?;
        Ok(self.layout(
            SyntaxKind::ExtensionDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(extension_keyword),
                Some(extended_type),
                inheritance_clause,
                generic_where_clause,
                Some(member_block),
            ],
        ))
    }

    fn parse_member_block_item(&mut self) -> PResult<(Raw<'a>, bool)> {
        self.check_nesting()?;
        let mut attach_semicolon = false;
        let declaration = if self.at(TokenKind::PoundSourceLocation) {
            self.parse_pound_source_location_directive()?
        } else if self.at(TokenKind::PoundIf) && !self.at_if_config_of_attributes() {
            self.parse_pound_if_directive(|parser| {
                parser
                    .parse_member_decl_list(|parser| parser.at_end_of_if_config_clause_body())
                    .map(Some)
            })?
        } else if self.at_start_of_declaration(true, true) {
            attach_semicolon = true;
            self.parse_declaration(DeclarationParseContext::MemberDeclList)?
        } else {
            return self.error("unexpected code in member block");
        };
        let semicolon = if attach_semicolon {
            self.consume_if(TokenKind::Semicolon)
        } else {
            None
        };
        if self.at(TokenKind::Semicolon) {
            return self.error("unexpected ';' separator");
        }
        let item = self.layout(SyntaxKind::MemberBlockItem, &[Some(declaration), semicolon]);
        Ok((item, semicolon.is_some()))
    }

    pub(super) fn parse_member_decl_list(
        &mut self,
        stop_condition: impl Fn(&Self) -> bool,
    ) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        let mut needs_separator = false;
        while !stop_condition(self)
            && !self.at(TokenKind::EndOfFile)
            && self.has_progressed(&mut progress)
        {
            if needs_separator && !self.at_start_of_line() {
                return self.error(
                    "consecutive declarations on a line must be separated by newline or ';'",
                );
            }
            let (item, has_semicolon) = self.parse_member_block_item()?;
            needs_separator = !has_semicolon;
            elements.push(item);
        }
        Ok(self.collection(SyntaxKind::MemberBlockItemList, &elements))
    }

    pub(super) fn parse_member_block(&mut self) -> PResult<Raw<'a>> {
        let left_brace = self.expect(TokenKind::LeftBrace, "'{' in member block")?;
        let members = self.parse_member_decl_list(|parser| parser.at_end_of_code_block())?;
        let right_brace = self.expect(TokenKind::RightBrace, "'}' to end member block")?;
        Ok(self.layout(
            SyntaxKind::MemberBlock,
            &[Some(left_brace), Some(members), Some(right_brace)],
        ))
    }

    fn parse_enum_case_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let case_keyword = self.consume_keyword();
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        loop {
            let (element, has_trailing_comma) = self.parse_enum_case_element()?;
            elements.push(element);
            if !has_trailing_comma || !self.has_progressed(&mut progress) {
                break;
            }
        }
        let elements = self.collection(SyntaxKind::EnumCaseElementList, &elements);
        Ok(self.layout(
            SyntaxKind::EnumCaseDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(case_keyword),
                Some(elements),
            ],
        ))
    }

    fn parse_enum_case_element(&mut self) -> PResult<(Raw<'a>, bool)> {
        let name = self.expect_identifier(false, false)?;
        if self.at_prefix("<") {
            return self.error("generic parameters are not permitted in enum cases");
        }
        let parameter_clause = if self.at(TokenKind::LeftParen) {
            Some(self.parse_parameter_clause(
                SyntaxKind::EnumCaseParameterClause,
                SyntaxKind::EnumCaseParameterList,
                Self::parse_enum_case_parameter,
            )?)
        } else {
            None
        };
        let raw_value = self.parse_optional_initializer_clause(ExprFlavor::Basic)?;
        let trailing_comma = self.consume_if(TokenKind::Comma);
        let element = self.layout(
            SyntaxKind::EnumCaseElement,
            &[Some(name), parameter_clause, raw_value, trailing_comma],
        );
        Ok((element, trailing_comma.is_some()))
    }

    fn parse_type_initializer_clause(&mut self, equal: Raw<'a>) -> PResult<Raw<'a>> {
        let value = self.parse_type()?;
        Ok(self.layout(
            SyntaxKind::TypeInitializerClause,
            &[Some(equal), Some(value)],
        ))
    }

    fn parse_associated_type_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let associatedtype_keyword = self.consume_keyword();
        let name = self.expect_identifier(false, false)?;
        let inheritance_clause = self.parse_optional_inheritance()?;
        let initializer = match self.consume_if(TokenKind::Equal) {
            Some(equal) => Some(self.parse_type_initializer_clause(equal)?),
            None => None,
        };
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        Ok(self.layout(
            SyntaxKind::AssociatedTypeDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(associatedtype_keyword),
                Some(name),
                inheritance_clause,
                initializer,
                generic_where_clause,
            ],
        ))
    }

    fn consume_optional_mark(&mut self) -> Option<Raw<'a>> {
        self.consume_if([
            TokenKind::ExclamationMark.into(),
            TokenKind::PostfixQuestionMark.into(),
            TokenSpec::from(TokenKind::InfixQuestionMark).remapped(TokenKind::PostfixQuestionMark),
        ])
        .or_else(|| self.consume_if_contextual_punctuator("!", Some(TokenKind::ExclamationMark)))
    }

    fn parse_initializer_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let init_keyword = self.consume_keyword();
        let optional_mark = self.consume_optional_mark();
        let generic_parameter_clause = self.parse_optional_generic_parameters()?;
        let signature = self.parse_function_signature()?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        let body = self.parse_optional_code_block(false)?;
        Ok(self.layout(
            SyntaxKind::InitializerDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(init_keyword),
                optional_mark,
                generic_parameter_clause,
                Some(signature),
                generic_where_clause,
                body,
            ],
        ))
    }

    fn parse_deinitializer_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let deinit_keyword = self.consume_keyword();
        let effect_specifiers = self.parse_deinit_effect_specifiers()?;
        if self.at(TokenKind::Arrow)
            || self.can_recover_past_tokens(TokenKind::Arrow, TokenPrecedence::ExprKeyword)
        {
            return self.error("deinitializers cannot have a return clause");
        }
        let body = self.parse_optional_code_block(true)?;
        Ok(self.layout(
            SyntaxKind::DeinitializerDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(deinit_keyword),
                effect_specifiers,
                body,
            ],
        ))
    }

    fn parse_function_name(&mut self) -> PResult<Raw<'a>> {
        if !self.at((
            OPERATOR_KINDS,
            TokenKind::ExclamationMark,
            TokenKind::PrefixAmpersand,
        )) {
            let name = self.expect_identifier(false, false)?;
            if self.current.is_editor_placeholder() {
                return self.error("unexpected placeholder in function");
            }
            return Ok(name);
        }
        let text = self.current.text();
        let name = text
            .strip_suffix('<')
            .filter(|_| {
                !self.current.is_editor_placeholder()
                    && self.peek_at((TokenKind::Identifier, Keyword::Let))
            })
            .unwrap_or(text);
        Ok(self.consume_prefix(name, TokenKind::BinaryOperator))
    }

    fn parse_func_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let func_keyword = self.consume_keyword();
        let name = self.parse_function_name()?;
        let generic_parameter_clause = self.parse_optional_generic_parameters()?;
        let signature = self.parse_function_signature()?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        let body = self.parse_optional_code_block(true)?;
        Ok(self.layout(
            SyntaxKind::FunctionDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(func_keyword),
                Some(name),
                generic_parameter_clause,
                Some(signature),
                generic_where_clause,
                body,
            ],
        ))
    }

    fn parse_function_parameter_clause(&mut self) -> PResult<Raw<'a>> {
        self.parse_parameter_clause(
            SyntaxKind::FunctionParameterClause,
            SyntaxKind::FunctionParameterList,
            Self::parse_function_parameter,
        )
    }

    fn parse_function_signature(&mut self) -> PResult<Raw<'a>> {
        let parameter_clause = self.parse_function_parameter_clause()?;
        let effect_specifiers = self.parse_function_effect_specifiers()?;
        let return_clause = self.parse_optional_function_return_clause()?;
        Ok(self.layout(
            SyntaxKind::FunctionSignature,
            &[Some(parameter_clause), effect_specifiers, return_clause],
        ))
    }

    fn parse_subscript_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let subscript_keyword = self.consume_keyword();
        if (self.at(TokenKind::Identifier) && self.peek().text().starts_with('<'))
            || self.peek_at(TokenKind::LeftParen)
        {
            return self.error("subscripts cannot have a name");
        }
        let generic_parameter_clause = self.parse_optional_generic_parameters()?;
        let parameter_clause = self.parse_function_parameter_clause()?;
        let return_clause = self.parse_function_return_clause(true)?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        let accessor_block = self.parse_optional_subscript_accessors()?;
        Ok(self.layout(
            SyntaxKind::SubscriptDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(subscript_keyword),
                generic_parameter_clause,
                Some(parameter_clause),
                Some(return_clause),
                generic_where_clause,
                accessor_block,
            ],
        ))
    }

    fn parse_typealias_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let typealias_keyword = self.consume_keyword();
        let name = self.expect_identifier(false, false)?;
        let generic_parameter_clause = self.parse_optional_generic_parameters()?;
        let equal = self.expect(TokenKind::Equal, "'=' in typealias declaration")?;
        let initializer = self.parse_type_initializer_clause(equal)?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        Ok(self.layout(
            SyntaxKind::TypeAliasDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(typealias_keyword),
                Some(name),
                generic_parameter_clause,
                Some(initializer),
                generic_where_clause,
            ],
        ))
    }

    fn parse_macro_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let macro_keyword = self.consume_keyword();
        let name = self.expect_identifier(false, false)?;
        let generic_parameter_clause = self.parse_optional_generic_parameters()?;
        let signature = self.parse_function_signature()?;
        let definition = self.parse_optional_initializer_clause(ExprFlavor::Basic)?;
        let generic_where_clause = self.parse_optional_generic_where_clause()?;
        Ok(self.layout(
            SyntaxKind::MacroDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(macro_keyword),
                Some(name),
                generic_parameter_clause,
                Some(signature),
                definition,
                generic_where_clause,
            ],
        ))
    }

    fn parse_macro_expansion_declaration(&mut self, attrs: DeclAttributes<'a>) -> PResult<Raw<'a>> {
        let pound = self.consume_any_token();
        if has_trailing_trivia(pound) || self.current.leading_len > 0 {
            return self.error("extraneous whitespace after '#' is not permitted");
        }
        let module_selector = self.parse_module_selector_if_present()?;
        let macro_name = self.expect_identifier(false, true)?;
        let generic_argument_clause = if self.lookahead().can_parse_as_generic_argument_list() {
            Some(self.parse_generic_arguments()?)
        } else {
            None
        };
        let left_paren = self.consume_if(TokenSpec::from(TokenKind::LeftParen).on_same_line());
        let mut arguments = Vec::new();
        let mut right_paren = None;
        if left_paren.is_some() {
            arguments =
                self.parse_argument_list_elements(PatternContext::None, ExprFlavor::Basic, true)?;
            right_paren = Some(self.expect(TokenKind::RightParen, "')' to end macro expansion")?);
        }
        let (trailing_closure, additional_trailing_closures) =
            if self.at(TokenKind::LeftBrace) && self.at_valid_trailing_closure(ExprFlavor::Basic) {
                let (closure, additional) = self.parse_trailing_closures()?;
                (Some(closure), additional)
            } else {
                let none = self.collection(SyntaxKind::MultipleTrailingClosureElementList, &[]);
                (None, none)
            };
        let arguments = self.collection(SyntaxKind::LabeledExprList, &arguments);
        Ok(self.layout(
            SyntaxKind::MacroExpansionDecl,
            &[
                Some(attrs.attributes),
                Some(attrs.modifiers),
                Some(pound),
                module_selector,
                Some(macro_name),
                generic_argument_clause,
                left_paren,
                Some(arguments),
                right_paren,
                trailing_closure,
                Some(additional_trailing_closures),
            ],
        ))
    }
}
