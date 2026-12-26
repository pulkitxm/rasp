use super::declarations::DeclarationParseContext;
use super::expressions::{ExprFlavor, PatternContext};
use super::look::{Look, LoopProgress};
use super::names::DeclNameOptions;
use super::{LanguageMode, PResult, Parser, TokenSpec, has_trailing_trivia};
use crate::syntax::{Keyword, Raw, SyntaxKind, TokenKind};

pub(super) const DECLARATION_ATTRIBUTES_WITH_SPECIAL_SYNTAX: [Keyword; 20] = [
    Keyword::UBackDeploy,
    Keyword::UDocumentation,
    Keyword::UDynamicReplacement,
    Keyword::UEffects,
    Keyword::UImplements,
    Keyword::UOriginallyDefinedIn,
    Keyword::Specialized,
    Keyword::USpecialize,
    Keyword::USpiAvailable,
    Keyword::Rethrows,
    Keyword::Abi,
    Keyword::Attached,
    Keyword::Available,
    Keyword::BackDeployed,
    Keyword::Derivative,
    Keyword::Differentiable,
    Keyword::Freestanding,
    Keyword::Objc,
    Keyword::Sendable,
    Keyword::Transpose,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AttributeArgumentMode {
    Required,
    CustomAttribute,
    TypeAttribute,
    Optional,
    NoArgument,
}

type ParseArguments<'a> = fn(&mut Parser<'a>) -> PResult<Raw<'a>>;

impl<'a> Parser<'a> {
    fn parse_attribute_list_element(&mut self) -> PResult<Raw<'a>> {
        if self.at(TokenKind::PoundIf) {
            self.parse_pound_if_directive(|parser| parser.parse_attribute_list().map(Some))
        } else {
            self.parse_attribute()
        }
    }

    pub(super) fn parse_attribute_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        let mut progress = LoopProgress::default();
        while self.has_progressed(&mut progress)
            && (self.at(TokenKind::AtSign) || self.at_if_config_of_attributes())
        {
            elements.push(self.parse_attribute_list_element()?);
        }
        Ok(self.collection(SyntaxKind::AttributeList, &elements))
    }

    pub(super) fn parse_attribute_with(
        &mut self,
        argument_mode: AttributeArgumentMode,
        parse_arguments: impl FnOnce(&mut Self) -> PResult<Raw<'a>>,
    ) -> PResult<Raw<'a>> {
        let at_sign = self.expect_attribute_at_sign()?;
        let attribute_name = self.parse_attribute_name()?;
        let name_has_trailing_space = has_trailing_trivia(attribute_name);
        let should_parse_argument = match argument_mode {
            AttributeArgumentMode::Required => true,
            AttributeArgumentMode::CustomAttribute | AttributeArgumentMode::Optional => {
                self.at_attribute_or_specifier_argument(name_has_trailing_space)
            }
            AttributeArgumentMode::TypeAttribute => {
                self.at_attribute_or_specifier_argument(name_has_trailing_space)
                    && !(self.language_mode == LanguageMode::Swift5
                        && self.at_function_type_parameters())
            }
            AttributeArgumentMode::NoArgument => false,
        };
        if !should_parse_argument {
            return Ok(self.attribute(at_sign, attribute_name, None));
        }
        if self.language_mode == LanguageMode::Swift6
            && (name_has_trailing_space || self.current.leading_len > 0)
        {
            return self.error("extraneous whitespace before '(' is not permitted");
        }
        let left_paren = self.expect(TokenKind::LeftParen, "'(' in attribute")?;
        let arguments = parse_arguments(self)?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end attribute")?;
        Ok(self.attribute(
            at_sign,
            attribute_name,
            Some([left_paren, arguments, right_paren]),
        ))
    }

    fn expect_attribute_at_sign(&mut self) -> PResult<Raw<'a>> {
        if self.language_mode == LanguageMode::Swift6
            && self.at(TokenKind::AtSign)
            && (self.current.trailing_len > 0 || self.peek().leading_len > 0)
        {
            return self.error("extraneous whitespace after '@' is not permitted");
        }
        self.expect(TokenKind::AtSign, "'@' in attribute")
    }

    fn attribute(
        &self,
        at_sign: Raw<'a>,
        attribute_name: Raw<'a>,
        arguments: Option<[Raw<'a>; 3]>,
    ) -> Raw<'a> {
        let [left_paren, arguments, right_paren] =
            arguments.map_or([None; 3], |children| children.map(Some));
        self.layout(
            SyntaxKind::Attribute,
            &[
                Some(at_sign),
                Some(attribute_name),
                left_paren,
                arguments,
                right_paren,
            ],
        )
    }

    pub(super) fn parse_attribute(&mut self) -> PResult<Raw<'a>> {
        let builtin = self.unless_peek_module_selector(|look| {
            look.peek_at(DECLARATION_ATTRIBUTES_WITH_SPECIAL_SYNTAX)
                .then_some(look.peek().keyword)
                .flatten()
        });
        let (argument_mode, parse_arguments): (_, ParseArguments<'a>) = match builtin {
            Some(Keyword::Rethrows) => return self.parse_rethrows_attribute(),
            Some(Keyword::Sendable) => (
                AttributeArgumentMode::NoArgument,
                Self::parse_custom_attribute_arguments,
            ),
            Some(Keyword::Objc) => (
                AttributeArgumentMode::Optional,
                Self::parse_objective_c_selector,
            ),
            Some(Keyword::Attached | Keyword::Freestanding) => (
                AttributeArgumentMode::CustomAttribute,
                Self::parse_macro_role_arguments,
            ),
            Some(keyword) => (
                AttributeArgumentMode::Required,
                Self::required_argument_parser(keyword),
            ),
            None => (
                AttributeArgumentMode::CustomAttribute,
                Self::parse_custom_attribute_arguments,
            ),
        };
        self.parse_attribute_with(argument_mode, parse_arguments)
    }

    fn required_argument_parser(keyword: Keyword) -> ParseArguments<'a> {
        match keyword {
            Keyword::Abi => Self::parse_abi_attribute_arguments,
            Keyword::Available | Keyword::USpiAvailable => {
                Self::parse_availability_argument_spec_list
            }
            Keyword::BackDeployed | Keyword::UBackDeploy => {
                Self::parse_back_deployed_attribute_arguments
            }
            Keyword::Differentiable => Self::parse_differentiable_attribute_arguments,
            Keyword::Derivative | Keyword::Transpose => Self::parse_derivative_attribute_arguments,
            Keyword::Specialized => Self::parse_specialized_attribute_argument,
            Keyword::USpecialize => Self::parse_specialize_attribute_argument_list,
            Keyword::UDynamicReplacement => Self::parse_dynamic_replacement_attribute_arguments,
            Keyword::UDocumentation => Self::parse_documentation_attribute_arguments,
            Keyword::UEffects => Self::parse_effects_attribute_arguments,
            Keyword::UImplements => Self::parse_implements_attribute_arguments,
            Keyword::UOriginallyDefinedIn => Self::parse_originally_defined_in_attribute_arguments,
            _ => Self::parse_custom_attribute_arguments,
        }
    }

    fn parse_rethrows_attribute(&mut self) -> PResult<Raw<'a>> {
        let at_sign = self.expect(TokenKind::AtSign, "'@' in attribute")?;
        let name = self.expect(
            TokenSpec::from(Keyword::Rethrows).remapped(TokenKind::Identifier),
            "'rethrows'",
        )?;
        let name = self.layout(SyntaxKind::IdentifierType, &[None, Some(name), None]);
        Ok(self.attribute(at_sign, name, None))
    }

    fn parse_custom_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let arguments =
            self.parse_argument_list_elements(PatternContext::None, ExprFlavor::Basic, true)?;
        Ok(self.collection(SyntaxKind::LabeledExprList, &arguments))
    }

    fn parse_effects_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let mut tokens = Vec::new();
        while !self.at([TokenKind::RightParen, TokenKind::EndOfFile]) {
            tokens.push(self.consume_any_token());
        }
        Ok(self.collection(SyntaxKind::EffectsAttributeArgumentList, &tokens))
    }

    fn labeled_expr_of_identifier(
        &self,
        identifier: Raw<'a>,
        trailing_comma: Option<Raw<'a>>,
    ) -> Raw<'a> {
        let expression = self.layout(
            SyntaxKind::DeclReferenceExpr,
            &[None, Some(identifier), None],
        );
        self.layout(
            SyntaxKind::LabeledExpr,
            &[None, None, Some(expression), trailing_comma],
        )
    }

    fn parse_macro_role_arguments(&mut self) -> PResult<Raw<'a>> {
        let role = self.expect(
            [
                TokenSpec::from(TokenKind::Identifier),
                TokenSpec::from(Keyword::Extension).remapped(TokenKind::Identifier),
            ],
            "macro role",
        )?;
        let role_trailing_comma = self.consume_if(TokenKind::Comma);
        let mut elements = vec![self.labeled_expr_of_identifier(role, role_trailing_comma)];
        elements.extend(self.parse_argument_list_elements(
            PatternContext::None,
            ExprFlavor::AttributeArguments,
            false,
        )?);
        Ok(self.collection(SyntaxKind::LabeledExprList, &elements))
    }

    pub(super) fn parse_differentiable_attribute(&mut self) -> PResult<Raw<'a>> {
        let at_sign = self.expect(TokenKind::AtSign, "'@' in attribute")?;
        let name = self.expect(
            TokenSpec::from(Keyword::Differentiable).remapped(TokenKind::Identifier),
            "'differentiable'",
        )?;
        let name = self.layout(SyntaxKind::IdentifierType, &[None, Some(name), None]);
        let left_paren = self.expect(TokenKind::LeftParen, "'(' in attribute")?;
        let arguments = self.parse_differentiable_attribute_arguments()?;
        let right_paren = self.expect(TokenKind::RightParen, "')' to end attribute")?;
        Ok(self.attribute(at_sign, name, Some([left_paren, arguments, right_paren])))
    }

    fn parse_differentiable_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let kind_specifier =
            self.consume_if([Keyword::UForward, Keyword::Reverse, Keyword::ULinear]);
        let kind_specifier_comma = kind_specifier.and_then(|_| self.consume_if(TokenKind::Comma));
        let arguments = if self.at(Keyword::Wrt) {
            Some(self.parse_differentiability_with_respect_to_argument()?)
        } else {
            None
        };
        let arguments_comma = arguments.and_then(|_| self.consume_if(TokenKind::Comma));
        let where_clause = self.parse_optional_generic_where_clause()?;
        Ok(self.layout(
            SyntaxKind::DifferentiableAttributeArguments,
            &[
                kind_specifier,
                kind_specifier_comma,
                arguments,
                arguments_comma,
                where_clause,
            ],
        ))
    }

    fn parse_differentiability_with_respect_to_argument(&mut self) -> PResult<Raw<'a>> {
        let wrt = self.expect(Keyword::Wrt, "'wrt'")?;
        let colon = self.expect(TokenKind::Colon, "':'")?;
        let arguments = match self.consume_if(TokenKind::LeftParen) {
            Some(left_paren) => self.parse_differentiability_arguments(left_paren)?,
            None => match self.parse_differentiability_argument() {
                Some(argument) => argument,
                None => return self.expected("identifier in '@differentiable' argument"),
            },
        };
        Ok(self.layout(
            SyntaxKind::DifferentiabilityWithRespectToArgument,
            &[Some(wrt), Some(colon), Some(arguments)],
        ))
    }

    fn parse_differentiability_arguments(&mut self, left_paren: Raw<'a>) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        while let Some(argument) = self.parse_differentiability_argument() {
            elements.push(argument);
        }
        let right_paren = self.expect(TokenKind::RightParen, "')' to end arguments")?;
        let arguments = self.collection(SyntaxKind::DifferentiabilityArgumentList, &elements);
        Ok(self.layout(
            SyntaxKind::DifferentiabilityArguments,
            &[Some(left_paren), Some(arguments), Some(right_paren)],
        ))
    }

    fn parse_differentiability_argument(&mut self) -> Option<Raw<'a>> {
        let argument = self.consume_if((
            TokenKind::Identifier,
            TokenKind::IntegerLiteral,
            Keyword::SelfKw,
        ))?;
        let trailing_comma = self.consume_if(TokenKind::Comma);
        Some(self.layout(
            SyntaxKind::DifferentiabilityArgument,
            &[Some(argument), trailing_comma],
        ))
    }

    fn parse_derivative_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let of_label = self.expect(Keyword::Of, "'of'")?;
        let colon = self.expect(TokenKind::Colon, "':'")?;
        let original_decl_name = self.parse_qualified_declaration_name()?;
        let period = self.consume_if(TokenKind::Period);
        let accessor = match period {
            Some(_) => Some(self.expect(
                [Keyword::Get, Keyword::Set, Keyword::UModify],
                "accessor name",
            )?),
            None => None,
        };
        let comma = self.consume_if(TokenKind::Comma);
        let arguments = match comma {
            Some(_) => Some(self.parse_differentiability_with_respect_to_argument()?),
            None => None,
        };
        Ok(self.layout(
            SyntaxKind::DerivativeAttributeArguments,
            &[
                Some(of_label),
                Some(colon),
                Some(original_decl_name),
                period,
                accessor,
                comma,
                arguments,
            ],
        ))
    }

    fn parse_objective_c_selector(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        loop {
            if let Some(colon) = self.consume_if_prefix(":", TokenKind::Colon) {
                elements.push(self.layout(SyntaxKind::ObjCSelectorPiece, &[None, Some(colon)]));
                continue;
            }
            if !(self.at([TokenKind::Identifier, TokenKind::Wildcard])
                || self.current.is_lexer_classified_keyword())
            {
                break;
            }
            let name = self.consume_any_token_as(TokenKind::Identifier);
            if self.at(TokenKind::RightParen) && elements.is_empty() {
                elements.push(self.layout(SyntaxKind::ObjCSelectorPiece, &[Some(name), None]));
                break;
            }
            let colon = self.expect_prefix(":", TokenKind::Colon)?;
            elements.push(self.layout(SyntaxKind::ObjCSelectorPiece, &[Some(name), Some(colon)]));
        }
        Ok(self.collection(SyntaxKind::ObjCSelectorPieceList, &elements))
    }

    fn parse_specialized_attribute_argument(&mut self) -> PResult<Raw<'a>> {
        let where_clause = self.parse_generic_where_clause()?;
        Ok(self.layout(
            SyntaxKind::SpecializedAttributeArgument,
            &[Some(where_clause)],
        ))
    }

    fn parse_specialize_attribute_argument_list(&mut self) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        while let Some(element) = self.parse_specialize_attribute_argument()? {
            elements.push(element);
        }
        elements.extend(self.parse_optional_generic_where_clause()?);
        Ok(self.collection(SyntaxKind::SpecializeAttributeArgumentList, &elements))
    }

    fn parse_specialize_attribute_argument(&mut self) -> PResult<Option<Raw<'a>>> {
        let Some(spec) = self.find([
            Keyword::Target,
            Keyword::Availability,
            Keyword::Exported,
            Keyword::Kind,
            Keyword::Spi,
            Keyword::SpiModule,
        ]) else {
            return Ok(None);
        };
        let label = self.eat(spec);
        let colon = self.expect(TokenKind::Colon, "':'")?;
        let (kind, value) = match spec.keyword {
            Some(Keyword::Target) => (
                SyntaxKind::SpecializeTargetFunctionArgument,
                self.parse_decl_reference_expr(
                    DeclNameOptions::ZERO_ARG_COMPOUND_NAMES
                        | DeclNameOptions::KEYWORDS_USING_SPECIAL_NAMES
                        | DeclNameOptions::OPERATORS,
                )?,
            ),
            Some(Keyword::Availability) => {
                let availability = self.parse_availability_argument_spec_list()?;
                let semicolon = self.expect(TokenKind::Semicolon, "';'")?;
                return Ok(Some(self.layout(
                    SyntaxKind::SpecializeAvailabilityArgument,
                    &[
                        Some(label),
                        Some(colon),
                        Some(availability),
                        Some(semicolon),
                    ],
                )));
            }
            Some(Keyword::Exported) => (
                SyntaxKind::LabeledSpecializeArgument,
                self.expect([Keyword::True, Keyword::False], "'true' or 'false'")?,
            ),
            Some(Keyword::Kind) => (
                SyntaxKind::LabeledSpecializeArgument,
                self.parse_any_identifier()?,
            ),
            _ => (
                SyntaxKind::LabeledSpecializeArgument,
                self.consume_any_token(),
            ),
        };
        let trailing_comma = self.consume_if(TokenKind::Comma);
        Ok(Some(self.layout(
            kind,
            &[Some(label), Some(colon), Some(value), trailing_comma],
        )))
    }

    fn parse_implements_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let implemented_type = self.parse_type()?;
        let comma = self.expect(TokenKind::Comma, "','")?;
        let decl_name = self.parse_decl_reference_expr(
            DeclNameOptions::ZERO_ARG_COMPOUND_NAMES | DeclNameOptions::OPERATORS,
        )?;
        Ok(self.layout(
            SyntaxKind::ImplementsAttributeArguments,
            &[Some(implemented_type), Some(comma), Some(decl_name)],
        ))
    }

    pub(super) fn parse_isolated_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let isolation_kind = self.expect_identifier(false, true)?;
        let element = self.labeled_expr_of_identifier(isolation_kind, None);
        Ok(self.collection(SyntaxKind::LabeledExprList, &[element]))
    }

    fn parse_abi_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        if self.at(TokenKind::RightParen) {
            return self.expected("declaration in '@abi'");
        }
        if self.at(TokenKind::PoundIf) {
            return self.error("conditional compilation not permitted in '@abi'");
        }
        let start = self.current;
        let decl = self.parse_declaration(DeclarationParseContext::ArgumentList)?;
        if !matches!(
            decl.kind,
            SyntaxKind::AssociatedTypeDecl
                | SyntaxKind::DeinitializerDecl
                | SyntaxKind::EnumCaseDecl
                | SyntaxKind::FunctionDecl
                | SyntaxKind::InitializerDecl
                | SyntaxKind::MissingDecl
                | SyntaxKind::SubscriptDecl
                | SyntaxKind::TypeAliasDecl
                | SyntaxKind::VariableDecl
        ) {
            return Err(super::ParseError {
                offset: start.start + start.leading_len,
                message: "declaration is not permitted in '@abi'".to_owned(),
            });
        }
        Ok(self.layout(SyntaxKind::AbiAttributeArguments, &[Some(decl)]))
    }

    fn parse_platform_version_items(
        &mut self,
        allow_star_as_version_number: bool,
    ) -> PResult<Raw<'a>> {
        let mut elements = Vec::new();
        loop {
            let platform_version = self.parse_platform_version(allow_star_as_version_number)?;
            let trailing_comma = self.consume_if(TokenKind::Comma);
            elements.push(self.layout(
                SyntaxKind::PlatformVersionItem,
                &[Some(platform_version), trailing_comma],
            ));
            if trailing_comma.is_none() {
                return Ok(self.collection(SyntaxKind::PlatformVersionItemList, &elements));
            }
        }
    }

    fn parse_back_deployed_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let label = self.expect(Keyword::Before, "'before'")?;
        let colon = self.expect(TokenKind::Colon, "':'")?;
        let platforms = self.parse_platform_version_items(false)?;
        Ok(self.layout(
            SyntaxKind::BackDeployedAttributeArguments,
            &[Some(label), Some(colon), Some(platforms)],
        ))
    }

    fn parse_originally_defined_in_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let module_label = self.expect(Keyword::Module, "'module'")?;
        let colon = self.expect(TokenKind::Colon, "':'")?;
        let module_name = self.parse_string_literal()?;
        let comma = self.expect(TokenKind::Comma, "','")?;
        let platforms = self.parse_platform_version_items(true)?;
        Ok(self.layout(
            SyntaxKind::OriginallyDefinedInAttributeArguments,
            &[
                Some(module_label),
                Some(colon),
                Some(module_name),
                Some(comma),
                Some(platforms),
            ],
        ))
    }

    fn parse_dynamic_replacement_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let label = self.expect(Keyword::For, "'for'")?;
        let colon = self.expect(TokenKind::Colon, "':'")?;
        let decl_name = self.parse_decl_reference_expr(
            DeclNameOptions::ZERO_ARG_COMPOUND_NAMES
                | DeclNameOptions::KEYWORDS_USING_SPECIAL_NAMES
                | DeclNameOptions::OPERATORS,
        )?;
        Ok(self.layout(
            SyntaxKind::DynamicReplacementAttributeArguments,
            &[Some(label), Some(colon), Some(decl_name)],
        ))
    }

    fn parse_documentation_attribute_arguments(&mut self) -> PResult<Raw<'a>> {
        let mut arguments = Vec::new();
        loop {
            let is_visibility = self.at(Keyword::Visibility);
            let label = self.expect(
                [Keyword::Visibility, Keyword::Metadata],
                "'visibility' or 'metadata'",
            )?;
            let colon = self.expect(TokenKind::Colon, "':'")?;
            let value = if is_visibility {
                self.parse_documentation_visibility()?
            } else {
                match self.consume_if(TokenKind::Identifier) {
                    Some(identifier) => identifier,
                    None => self.parse_string_literal()?,
                }
            };
            let trailing_comma = self.consume_if(TokenKind::Comma);
            arguments.push(self.layout(
                SyntaxKind::DocumentationAttributeArgument,
                &[Some(label), Some(colon), Some(value), trailing_comma],
            ));
            if trailing_comma.is_none() {
                return Ok(
                    self.collection(SyntaxKind::DocumentationAttributeArgumentList, &arguments)
                );
            }
        }
    }

    fn parse_documentation_visibility(&mut self) -> PResult<Raw<'a>> {
        self.expect(
            [
                Keyword::Private,
                Keyword::Fileprivate,
                Keyword::Internal,
                Keyword::Package,
                Keyword::Public,
                Keyword::Open,
            ],
            "access level",
        )
    }
}

impl Look<'_> {
    pub(super) fn at_attribute_or_specifier_argument(&self, last_token_had_space: bool) -> bool {
        if !self.at(TokenSpec::from(TokenKind::LeftParen).on_same_line()) {
            return false;
        }
        if !last_token_had_space && self.current.leading_len == 0 {
            return true;
        }
        let mut lookahead = self.lookahead();
        lookahead.skip_single();
        lookahead.at(TokenKind::AtSign) || lookahead.at_start_of_declaration(true, false)
    }

    pub(super) fn can_parse_custom_attribute(&mut self) -> bool {
        let mut lookahead = self.lookahead();
        if !lookahead.can_parse_simple_type() || lookahead.tokens_consumed == 0 {
            return false;
        }
        for _ in 1..lookahead.tokens_consumed {
            self.skip_token();
        }
        let has_space = self.current.trailing_len > 0;
        self.skip_token();
        if self.at_attribute_or_specifier_argument(has_space) {
            let before = *self;
            self.skip_single();
            if self.lookahead().can_parse_function_type_arrow() {
                *self = before;
            }
        }
        true
    }

    fn at_function_type_parameters(&self) -> bool {
        let mut lookahead = self.lookahead();
        lookahead.skip_single();
        lookahead.can_parse_function_type_arrow()
    }
}
