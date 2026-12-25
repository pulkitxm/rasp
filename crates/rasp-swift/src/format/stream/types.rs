use super::arrange::ArgumentList;
use super::{LAST_RESORT, LOOSE_CLOSE, TokenStreamCreator, drop_last};
use crate::format::token::{BreakKind, Token};
use crate::syntax::*;

impl<'a> TokenStreamCreator<'a> {
    pub fn visit_dictionary_type(&mut self, node: DictionaryTypeSyntax<'a>) {
        self.after(node.colon(), &[Token::BREAK]);
    }

    pub fn visit_inline_array_type(&mut self, node: InlineArrayTypeSyntax<'a>) {
        self.arrange_inconsistent_delimiters(node.left_square(), node.right_square());
        self.before(node.separator(), &[Token::SPACE]);
        self.after(node.separator(), &[Token::BREAK]);
    }

    pub fn visit_tuple_type(&mut self, node: TupleTypeSyntax<'a>) {
        self.arrange_inconsistent_delimiters(node.left_paren(), node.right_paren());
    }

    pub fn visit_tuple_type_element(&mut self, node: TupleTypeElementSyntax<'a>) {
        self.arrange_parameter(
            *node,
            None,
            node.second_name(),
            node.colon(),
            node.trailing_comma(),
        );
    }

    pub fn visit_function_type(&mut self, node: FunctionTypeSyntax<'a>) {
        self.arrange_inconsistent_delimiters(node.left_paren(), node.right_paren());
    }

    pub fn visit_generic_argument_clause(&mut self, node: GenericArgumentClauseSyntax<'a>) {
        if node.arguments().is_empty() {
            self.after(node.left_angle(), &[Token::SPACE]);
            return;
        }
        self.arrange_inconsistent_delimiters(node.left_angle(), node.right_angle());
    }

    pub fn visit_generic_argument(&mut self, node: GenericArgumentSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.close_list_element(*node, node.trailing_comma());
    }

    pub fn visit_attributed_type(&mut self, node: AttributedTypeSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        let line_break = Token::break_newlines(BreakKind::Continue, LAST_RESORT);
        for specifier in node.specifiers().iter() {
            self.after(specifier.last_token(), std::slice::from_ref(&line_break));
        }
        self.arrange_attributes(node.attributes(), false, &line_break, false);
        for specifier in node.late_specifiers().iter() {
            self.after(specifier.last_token(), std::slice::from_ref(&line_break));
        }
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_type_annotation(&mut self, node: TypeAnnotationSyntax<'a>) {
        let type_ = node.type_();
        self.before(type_.first_token(), &[Token::OPEN]);
        self.after(type_.last_token(), &[Token::Close]);
    }

    pub fn visit_some_or_any_type(&mut self, node: SomeOrAnyTypeSyntax<'a>) {
        self.after(node.some_or_any_specifier(), &[Token::SPACE]);
    }

    pub fn visit_pack_element_type(&mut self, node: PackElementTypeSyntax<'a>) {
        self.after(node.each_keyword(), &[Token::SPACE]);
    }

    pub fn visit_pack_expansion_type(&mut self, node: PackExpansionTypeSyntax<'a>) {
        self.after(node.repeat_keyword(), &[Token::BREAK]);
    }

    pub fn visit_member_type(&mut self, node: MemberTypeSyntax<'a>) {
        self.before(node.period(), &[Token::brk(BreakKind::Continue, 0)]);
    }

    pub fn visit_composition_type_element(&mut self, node: CompositionTypeElementSyntax<'a>) {
        self.before(node.ampersand(), &[Token::BREAK]);
        self.after(node.ampersand(), &[Token::SPACE]);
    }

    pub fn visit_attribute(&mut self, node: AttributeSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        if let Some(arguments) = node.arguments() {
            self.arrange_attribute_arguments(node, arguments);
        }
        self.after(node.last_token(), &[Token::Close]);
    }

    fn arrange_attribute_arguments(&mut self, node: AttributeSyntax<'a>, arguments: Syntax<'a>) {
        let (left_paren, right_paren) = (node.left_paren(), node.right_paren());
        if let Some(arguments) = arguments.as_::<LabeledExprListSyntax<'a>>() {
            if left_paren.is_some() && right_paren.is_some() {
                self.arrange_function_call_argument_list(&ArgumentList {
                    left_delimiter: left_paren,
                    arguments,
                    right_delimiter: right_paren,
                    forces_break_before_right_delimiter: false,
                });
            }
        } else {
            let consistency = self.argument_list_consistency();
            self.arrange_delimiters(left_paren, right_paren, consistency);
        }
    }

    pub fn visit_availability_argument_list(&mut self, node: AvailabilityArgumentListSyntax<'a>) {
        self.insert_tokens(&[Token::brk(BreakKind::Same, 1)], node);
    }

    pub fn visit_originally_defined_in_attribute_arguments(
        &mut self,
        node: OriginallyDefinedInAttributeArgumentsSyntax<'a>,
    ) {
        self.after(node.colon(), &[Token::brk(BreakKind::Same, 1)]);
        self.after(node.comma(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_documentation_attribute_argument(
        &mut self,
        node: DocumentationAttributeArgumentSyntax<'a>,
    ) {
        self.after(node.colon(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_availability_labeled_argument(
        &mut self,
        node: AvailabilityLabeledArgumentSyntax<'a>,
    ) {
        self.before(node.label(), &[Token::OPEN]);

        let is_multiline_string = node
            .value()
            .as_::<SimpleStringLiteralExprSyntax<'a>>()
            .is_some_and(|string| {
                string.opening_quote().token_kind() == TokenKind::MultilineStringQuote
            });
        let last_token = node.value().last_token();
        if is_multiline_string {
            self.after(
                node.colon(),
                &[Token::break_newlines(BreakKind::OPEN, LAST_RESORT)],
            );
            self.after(last_token, &[Token::brk(LOOSE_CLOSE, 0), Token::Close]);
        } else {
            self.after(
                node.colon(),
                &[Token::break_newlines(BreakKind::Continue, LAST_RESORT)],
            );
            self.after(last_token, &[Token::Close]);
        }
    }

    pub fn visit_platform_version_item_list(&mut self, node: PlatformVersionItemListSyntax<'a>) {
        self.insert_tokens(&[Token::brk(BreakKind::Same, 1)], node);
    }

    pub fn visit_platform_version(&mut self, node: PlatformVersionSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.after(node.platform(), &[Token::BREAK]);
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_back_deployed_attribute_arguments(
        &mut self,
        node: BackDeployedAttributeArgumentsSyntax<'a>,
    ) {
        let platforms = node.platforms();
        let consistency = self.argument_list_consistency();
        self.before(
            platforms.first_token(),
            &[Token::brk(BreakKind::OPEN, 1), Token::Open(consistency)],
        );
        self.after(
            platforms.last_token(),
            &[Token::brk(BreakKind::CLOSE, 0), Token::Close],
        );
    }

    pub fn visit_effects_attribute_argument_list(
        &mut self,
        node: EffectsAttributeArgumentListSyntax<'a>,
    ) {
        for token in drop_last(node) {
            if token
                .trailing_trivia()
                .iter()
                .any(|piece| piece.is_whitespace())
            {
                self.after(token, &[Token::SPACE]);
            }
        }
    }

    pub fn visit_differentiable_attribute_arguments(
        &mut self,
        node: DifferentiableAttributeArgumentsSyntax<'a>,
    ) {
        self.after(node.arguments_comma(), &[Token::brk(BreakKind::Same, 1)]);
        let needs_break_before_where_clause =
            node.arguments_comma().is_none() && node.arguments().is_some();

        if let Some(where_clause) = node.generic_where_clause() {
            if needs_break_before_where_clause {
                self.before(
                    where_clause.first_token(),
                    &[Token::brk(BreakKind::Same, 1)],
                );
            }
            self.before(where_clause.first_token(), &[Token::OPEN]);
            self.after(where_clause.last_token(), &[Token::Close]);
        }
    }

    pub fn visit_differentiability_arguments(
        &mut self,
        node: DifferentiabilityArgumentsSyntax<'a>,
    ) {
        self.arrange_inconsistent_delimiters(node.left_paren(), node.right_paren());
    }

    pub fn visit_differentiability_argument(&mut self, node: DifferentiabilityArgumentSyntax<'a>) {
        self.after(node.trailing_comma(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_derivative_attribute_arguments(
        &mut self,
        node: DerivativeAttributeArgumentsSyntax<'a>,
    ) {
        self.before(node.of_label(), &[Token::OPEN]);
        self.after(
            node.colon(),
            &[Token::break_newlines(BreakKind::Continue, LAST_RESORT)],
        );
        let last_token = node.comma().or(node.original_decl_name().last_token());
        self.after(last_token, &[Token::Close]);

        if let Some(arguments) = node.arguments() {
            self.before(
                arguments.first_token(),
                &[Token::brk(BreakKind::Same, 1), Token::OPEN],
            );
            self.after(arguments.last_token(), &[Token::Close]);
        }
    }

    pub fn visit_differentiability_with_respect_to_argument(
        &mut self,
        node: DifferentiabilityWithRespectToArgumentSyntax<'a>,
    ) {
        self.after(
            node.colon(),
            &[Token::break_newlines(BreakKind::Continue, LAST_RESORT)],
        );
    }
}
