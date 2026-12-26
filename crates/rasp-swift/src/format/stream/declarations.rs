use super::arrange::ArgumentList;
use super::contextual::is_nested_in_postfix_if_config;
use super::ignore::{should_formatter_ignore, should_formatter_ignore_file};
use super::stacking::is_groupable_right_hand_side;
use super::{CONTINUATION, LAST_RESORT, LOOSE_CLOSE, TokenStreamCreator, drop_last};
use crate::format::token::{
    BreakKind, GroupBreakStyle, NewlineBehavior, PrinterControlKind, Token,
};
use crate::format::verbatim::{IndentingBehavior, Verbatim};
use crate::syntax::*;

struct TypeDecl<'a> {
    node: Syntax<'a>,
    attributes: AttributeListSyntax<'a>,
    modifiers: DeclModifierListSyntax<'a>,
    type_keyword: TokenSyntax<'a>,
    identifier: Option<TokenSyntax<'a>>,
    generic_parameter_or_primary_associated_type_clause: Option<Syntax<'a>>,
    inheritance_clause: Option<InheritanceClauseSyntax<'a>>,
    generic_where_clause: Option<GenericWhereClauseSyntax<'a>>,
    member_block: MemberBlockSyntax<'a>,
}

macro_rules! type_decl {
    ($node:ident, $type_keyword:expr, $identifier:expr, $clause:expr) => {
        TypeDecl {
            node: *$node,
            attributes: $node.attributes(),
            modifiers: $node.modifiers(),
            type_keyword: $type_keyword,
            identifier: $identifier,
            generic_parameter_or_primary_associated_type_clause: $clause,
            inheritance_clause: $node.inheritance_clause(),
            generic_where_clause: $node.generic_where_clause(),
            member_block: $node.member_block(),
        }
    };
}

impl<'a> TokenStreamCreator<'a> {
    pub fn visit_class_decl(&mut self, node: ClassDeclSyntax<'a>) {
        let clause = node.generic_parameter_clause().map(SyntaxNode::syntax);
        let name = Some(node.name());
        self.arrange_type_decl_block(&type_decl!(node, node.class_keyword(), name, clause));
    }

    pub fn visit_actor_decl(&mut self, node: ActorDeclSyntax<'a>) {
        let clause = node.generic_parameter_clause().map(SyntaxNode::syntax);
        let name = Some(node.name());
        self.arrange_type_decl_block(&type_decl!(node, node.actor_keyword(), name, clause));
    }

    pub fn visit_struct_decl(&mut self, node: StructDeclSyntax<'a>) {
        let clause = node.generic_parameter_clause().map(SyntaxNode::syntax);
        let name = Some(node.name());
        self.arrange_type_decl_block(&type_decl!(node, node.struct_keyword(), name, clause));
    }

    pub fn visit_enum_decl(&mut self, node: EnumDeclSyntax<'a>) {
        let clause = node.generic_parameter_clause().map(SyntaxNode::syntax);
        let name = Some(node.name());
        self.arrange_type_decl_block(&type_decl!(node, node.enum_keyword(), name, clause));
    }

    pub fn visit_protocol_decl(&mut self, node: ProtocolDeclSyntax<'a>) {
        let clause = node
            .primary_associated_type_clause()
            .map(SyntaxNode::syntax);
        let name = Some(node.name());
        self.arrange_type_decl_block(&type_decl!(node, node.protocol_keyword(), name, clause));
    }

    pub fn visit_extension_decl(&mut self, node: ExtensionDeclSyntax<'a>) {
        let last_token_of_extended_type = node.extended_type().last_token();
        self.arrange_type_decl_block(&type_decl!(
            node,
            node.extension_keyword(),
            last_token_of_extended_type,
            None
        ));
    }

    pub fn visit_macro_decl(&mut self, node: MacroDeclSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        let separate = self.config.line_break_before_each_argument;
        self.arrange_attribute_list(node.attributes(), separate);

        let signature = node.signature();
        let must_break = signature.return_clause().is_some() || node.definition().is_some();
        self.arrange_signature(signature, must_break);

        let first_token = node.modifiers().first_token();
        self.before(first_token.or(Some(node.macro_keyword())), &[Token::OPEN]);
        self.after(node.macro_keyword(), &[Token::BREAK]);
        self.close_name_group(
            signature.parameter_clause(),
            node.generic_parameter_clause().is_some(),
        );

        if let Some(clause) = node.generic_where_clause() {
            self.open_generic_where_clause(clause);
            self.after(clause.last_token(), &[Token::Close]);
        }
        if let Some(definition) = node.definition() {
            self.after(definition.equal(), &[Token::OPEN]);
            self.after(definition.last_token(), &[Token::Close]);
        }
        self.after(node.last_token(), &[Token::Close]);
    }

    fn arrange_type_decl_block(&mut self, decl: &TypeDecl<'a>) {
        self.before(decl.node.first_token(), &[Token::OPEN]);
        self.arrange_declaration_attributes(decl.attributes);

        let first_token = decl.modifiers.first_token();
        self.before(first_token.or(Some(decl.type_keyword)), &[Token::OPEN]);
        self.after(decl.type_keyword, &[Token::BREAK]);

        self.arrange_body(decl.member_block);

        if let Some(clause) = decl.generic_where_clause {
            self.open_generic_where_clause(clause);
            self.after(decl.member_block.left_brace(), &[Token::Close]);
        }

        let last_token_before_brace = decl
            .inheritance_clause
            .map(|clause| clause.colon())
            .or_else(|| {
                decl.generic_parameter_or_primary_associated_type_clause
                    .and_then(Syntax::last_token)
            })
            .or(decl.identifier);
        self.after(last_token_before_brace, &[Token::Close]);
        self.after(decl.node.last_token(), &[Token::Close]);
    }

    fn open_generic_where_clause(&mut self, clause: GenericWhereClauseSyntax<'a>) {
        self.before(
            clause.first_token(),
            &[Token::brk(BreakKind::Same, 1), Token::OPEN],
        );
    }

    fn arrange_signature(
        &mut self,
        signature: FunctionSignatureSyntax<'a>,
        forces_break_before_right_paren: bool,
    ) {
        let clause = signature.parameter_clause();
        let has_arguments = !clause.parameters().is_empty();
        if has_arguments && self.config.prioritize_keeping_function_output_together {
            self.after(signature.last_token(), &[Token::Close]);
        }
        self.arrange_function_parameter_clause(clause, forces_break_before_right_paren);
    }

    fn arrange_function_parameter_clause(
        &mut self,
        clause: FunctionParameterClauseSyntax<'a>,
        forces_break_before_right_paren: bool,
    ) {
        self.arrange_parameter_clause(
            clause.left_paren(),
            clause.parameters(),
            clause.right_paren(),
            forces_break_before_right_paren,
        );
    }

    fn close_name_group(
        &mut self,
        clause: FunctionParameterClauseSyntax<'a>,
        has_generic_parameters: bool,
    ) {
        if has_generic_parameters || !clause.parameters().is_empty() {
            self.after(clause.left_paren(), &[Token::Close]);
        } else {
            self.after(clause.right_paren(), &[Token::Close]);
        }
    }

    pub fn visit_function_decl(&mut self, node: FunctionDeclSyntax<'a>) {
        let signature = node.signature();
        let must_break = node.body().is_some() || signature.return_clause().is_some();
        self.arrange_signature(signature, must_break);

        let first_token = node.modifiers().first_token();
        self.before(first_token.or(Some(node.func_keyword())), &[Token::OPEN]);
        self.after(node.func_keyword(), &[Token::BREAK]);
        self.close_name_group(
            signature.parameter_clause(),
            node.generic_parameter_clause().is_some(),
        );

        if node.name().token_kind() == TokenKind::BinaryOperator {
            self.after(node.name(), &[Token::SPACE]);
        }

        self.arrange_function_like_decl(
            *node,
            node.attributes(),
            node.generic_where_clause(),
            node.body(),
        );
    }

    pub fn visit_initializer_decl(&mut self, node: InitializerDeclSyntax<'a>) {
        let signature = node.signature();
        self.arrange_signature(signature, node.body().is_some());

        let first_token = node.modifiers().first_token();
        self.before(first_token.or(Some(node.init_keyword())), &[Token::OPEN]);
        self.close_name_group(
            signature.parameter_clause(),
            node.generic_parameter_clause().is_some(),
        );

        self.arrange_function_like_decl(
            *node,
            node.attributes(),
            node.generic_where_clause(),
            node.body(),
        );
    }

    pub fn visit_deinitializer_decl(&mut self, node: DeinitializerDeclSyntax<'a>) {
        self.arrange_function_like_decl(*node, node.attributes(), None, node.body());
    }

    pub fn visit_subscript_decl(&mut self, node: SubscriptDeclSyntax<'a>) {
        let clause = node.parameter_clause();
        let has_arguments = !clause.parameters().is_empty();
        self.before(node.first_token(), &[Token::OPEN]);

        if let Some(first_modifier_token) = node.modifiers().first_token() {
            self.before(first_modifier_token, &[Token::OPEN]);
            self.close_name_group(clause, node.generic_parameter_clause().is_some());
        }

        if has_arguments && self.config.prioritize_keeping_function_output_together {
            self.after(node.return_clause().last_token(), &[Token::Close]);
        }

        self.arrange_declaration_attributes(node.attributes());

        if let Some(where_clause) = node.generic_where_clause() {
            self.open_generic_where_clause(where_clause);
            self.after(where_clause.last_token(), &[Token::Close]);
        }

        self.before(node.return_clause().first_token(), &[Token::BREAK]);

        if let Some(accessor_block) = node.accessor_block() {
            self.arrange_accessor_block(accessor_block);
        }

        self.after(node.last_token(), &[Token::Close]);
        self.arrange_function_parameter_clause(clause, true);
    }

    fn arrange_function_like_decl(
        &mut self,
        node: Syntax<'a>,
        attributes: AttributeListSyntax<'a>,
        generic_where_clause: Option<GenericWhereClauseSyntax<'a>>,
        body: Option<CodeBlockSyntax<'a>>,
    ) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.arrange_declaration_attributes(attributes);
        if let Some(body) = body {
            self.arrange_body(body);
        }

        if let Some(clause) = generic_where_clause {
            self.open_generic_where_clause(clause);
            let left_brace = body.map(|body| body.left_brace());
            self.after(left_brace.or(clause.last_token()), &[Token::Close]);
        }
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_accessor_effect_specifiers(&mut self, node: AccessorEffectSpecifiersSyntax<'a>) {
        self.arrange_effect_specifiers(node.async_specifier(), node.throws_clause());
    }

    pub fn visit_function_effect_specifiers(&mut self, node: FunctionEffectSpecifiersSyntax<'a>) {
        self.arrange_effect_specifiers(node.async_specifier(), node.throws_clause());
    }

    pub fn visit_type_effect_specifiers(&mut self, node: TypeEffectSpecifiersSyntax<'a>) {
        self.arrange_effect_specifiers(node.async_specifier(), node.throws_clause());
    }

    fn arrange_effect_specifiers(
        &mut self,
        async_specifier: Option<TokenSyntax<'a>>,
        throws_clause: Option<ThrowsClauseSyntax<'a>>,
    ) {
        let throws_specifier = throws_clause.map(|clause| clause.throws_specifier());
        self.before(async_specifier, &[Token::BREAK]);
        self.before(throws_specifier, &[Token::BREAK]);
        if async_specifier.is_some() && throws_specifier.is_some() {
            self.before(async_specifier, &[Token::OPEN]);
            self.after(throws_specifier, &[Token::Close]);
        }
    }

    pub fn visit_accessor_decl_list(&mut self, node: AccessorDeclListSyntax<'a>) {
        for child in drop_last(node) {
            let newlines = if child.body().is_none() {
                NewlineBehavior::ELECTIVE
            } else {
                NewlineBehavior::SOFT
            };
            self.after(
                child.last_token(),
                &[Token::break_newlines(BreakKind::Same, newlines)],
            );
        }
    }

    pub fn visit_accessor_decl(&mut self, node: AccessorDeclSyntax<'a>) {
        self.arrange_declaration_attributes(node.attributes());
        if let Some(body) = node.body() {
            self.arrange_body(body);
        }
    }

    pub fn visit_macro_expansion_decl(&mut self, node: MacroExpansionDeclSyntax<'a>) {
        self.arrange_declaration_attributes(node.attributes());
        self.arrange_trailing_closure(node.trailing_closure());
        self.arrange_function_call_argument_list(&ArgumentList {
            left_delimiter: node.left_paren(),
            arguments: node.arguments(),
            right_delimiter: node.right_paren(),
            forces_break_before_right_delimiter: false,
        });
    }

    pub fn visit_enum_case_parameter_list(&mut self, node: EnumCaseParameterListSyntax<'a>) {
        self.mark_comma_delimited_region(
            node,
            EnumCaseParameterSyntax::trailing_comma,
            |last| match last.default_value() {
                Some(default_value) => *default_value,
                None => *last.type_(),
            },
            false,
        );
    }

    pub fn visit_function_parameter_clause(&mut self, node: FunctionParameterClauseSyntax<'a>) {
        let has_arguments = !node.parameters().is_empty();
        if has_arguments && self.config.prioritize_keeping_function_output_together {
            self.before(node.right_paren(), &[Token::OPEN]);
        }
    }

    pub fn visit_function_parameter_list(&mut self, node: FunctionParameterListSyntax<'a>) {
        self.mark_comma_delimited_region(
            node,
            FunctionParameterSyntax::trailing_comma,
            |last| match (last.default_value(), last.ellipsis()) {
                (Some(default_value), _) => *default_value,
                (None, Some(ellipsis)) => *ellipsis,
                (None, None) => *last.type_(),
            },
            false,
        );
    }

    pub fn visit_enum_case_parameter(&mut self, node: EnumCaseParameterSyntax<'a>) {
        self.arrange_parameter(
            *node,
            None,
            node.second_name(),
            node.colon(),
            node.trailing_comma(),
        );
    }

    pub fn visit_function_parameter(&mut self, node: FunctionParameterSyntax<'a>) {
        self.arrange_parameter(
            *node,
            Some(node.attributes()),
            node.second_name(),
            Some(node.colon()),
            node.trailing_comma(),
        );
    }

    pub fn visit_return_clause(&mut self, node: ReturnClauseSyntax<'a>) {
        let type_ = node.type_();
        let is_in_function_type = node
            .parent()
            .is_some_and(|parent| parent.is::<FunctionTypeSyntax<'a>>());
        if is_in_function_type {
            self.before(node.arrow(), &[Token::BREAK]);
            self.before(type_.first_token(), &[Token::BREAK]);
        } else {
            self.after(node.arrow(), &[Token::SPACE]);
        }
        if type_.is::<MemberTypeSyntax<'a>>() {
            self.before(type_.first_token(), &[Token::OPEN]);
            self.after(type_.last_token(), &[Token::Close]);
        }
    }

    pub fn visit_if_config_decl(&mut self, node: IfConfigDeclSyntax<'a>) {
        self.after(node.pound_endif(), &[Token::brk(BreakKind::Same, 0)]);
    }

    pub fn visit_if_config_clause(&mut self, node: IfConfigClauseSyntax<'a>) {
        let pound_keyword = node.pound_keyword();
        if pound_keyword.token_kind() != TokenKind::PoundElse {
            self.after(pound_keyword, &[Token::SPACE]);
        }

        let (open_kind, close_kind) = if self.config.indent_conditional_compilation_blocks {
            (BreakKind::OPEN, BreakKind::CLOSE)
        } else {
            (BreakKind::Same, BreakKind::Same)
        };

        let condition = node.condition();
        let token_to_open_with = condition
            .and_then(|condition| condition.last_token())
            .unwrap_or(pound_keyword);
        let last_element_token = node.elements().and_then(Syntax::last_token);
        let has_attributes = node
            .elements()
            .is_some_and(|elements| elements.is::<AttributeListSyntax<'a>>());
        let open_break = if has_attributes {
            Token::break_newlines(open_kind, NewlineBehavior::HARD)
        } else {
            Token::brk(open_kind, 1)
        };
        let close_newlines = if has_attributes && last_element_token.is_some() {
            NewlineBehavior::HARD
        } else {
            NewlineBehavior::SOFT
        };
        self.after(token_to_open_with, &[open_break, Token::OPEN]);

        let close_tokens = [
            Token::break_newlines(close_kind, close_newlines),
            Token::Close,
        ];
        match last_element_token {
            Some(last_element_token) => self.after(last_element_token, &close_tokens),
            None => self.before(token_to_open_with.next_token(), &close_tokens),
        }

        if let Some(condition) = condition
            && !is_nested_in_postfix_if_config(*node)
        {
            self.before(
                condition.first_token(),
                &[Token::PrinterControl(PrinterControlKind::DisableBreaking {
                    allow_discretionary: true,
                })],
            );
            self.after(
                condition.last_token(),
                &[
                    Token::PrinterControl(PrinterControlKind::EnableBreaking),
                    Token::brk(BreakKind::Reset, 0),
                ],
            );
        }
    }

    pub fn visit_member_block_item_list(&mut self, node: MemberBlockItemListSyntax<'a>) {
        let count = node.len();
        for (index, item) in node.iter().enumerate() {
            self.arrange_block_item(*item, item.semicolon(), index + 1 == count);
        }
    }

    pub fn visit_member_block_item(
        &mut self,
        node: MemberBlockItemSyntax<'a>,
    ) -> VisitorContinueKind {
        if should_formatter_ignore(*node) {
            self.append_formatter_ignored(*node);
            return VisitorContinueKind::SkipChildren;
        }
        VisitorContinueKind::VisitChildren
    }

    pub fn visit_source_file(&mut self, node: SourceFileSyntax<'a>) -> VisitorContinueKind {
        if should_formatter_ignore_file(node) {
            let verbatim = Verbatim::new(&node.description(), IndentingBehavior::None);
            self.append_token(Token::Verbatim(verbatim));
            return VisitorContinueKind::SkipChildren;
        }
        let line_end = Token::break_newlines(BreakKind::Same, NewlineBehavior::SOFT);
        self.after(node.shebang(), std::slice::from_ref(&line_end));
        self.after(node.end_of_file_token(), &[line_end]);
        VisitorContinueKind::VisitChildren
    }

    pub fn visit_code_block_item_list(&mut self, node: CodeBlockItemListSyntax<'a>) {
        let count = node.len();
        for (index, item) in node.iter().enumerate() {
            self.arrange_block_item(*item, item.semicolon(), index + 1 == count);
        }
    }

    fn arrange_block_item(
        &mut self,
        item: Syntax<'a>,
        semicolon: Option<TokenSyntax<'a>>,
        is_last: bool,
    ) {
        if should_formatter_ignore(item) {
            return;
        }
        self.before(item.first_token(), &[Token::OPEN]);
        let newlines = if !is_last && self.should_insert_newline(semicolon) {
            NewlineBehavior::SOFT
        } else {
            NewlineBehavior::ELECTIVE
        };
        let reset = Token::Break {
            kind: BreakKind::Reset,
            size: usize::from(semicolon.is_some()),
            newlines,
        };
        self.after(item.last_token(), &[Token::Close, reset]);
    }

    pub fn visit_code_block_item(&mut self, node: CodeBlockItemSyntax<'a>) -> VisitorContinueKind {
        if should_formatter_ignore(*node) {
            self.append_formatter_ignored(*node);
            return VisitorContinueKind::SkipChildren;
        }
        let if_expr = node
            .item()
            .as_::<ExpressionStmtSyntax<'a>>()
            .and_then(|statement| statement.expression().as_::<IfExprSyntax<'a>>());
        if let Some(if_expr) = if_expr {
            self.before(
                if_expr.conditions().first_token(),
                &[Token::Open(GroupBreakStyle::Consistent)],
            );
            self.after(if_expr.last_token(), &[Token::Close]);
        }
        VisitorContinueKind::VisitChildren
    }

    pub fn visit_enum_case_decl(&mut self, node: EnumCaseDeclSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.arrange_declaration_attributes(node.attributes());
        self.after(node.case_keyword(), &[Token::BREAK]);
        self.after(node.last_token(), &[Token::Close]);
    }

    pub fn visit_operator_decl(&mut self, node: OperatorDeclSyntax<'a>) {
        self.after(node.fixity_specifier(), &[Token::BREAK]);
        self.after(node.operator_keyword(), &[Token::BREAK]);
    }

    pub fn visit_operator_precedence_and_types(
        &mut self,
        node: OperatorPrecedenceAndTypesSyntax<'a>,
    ) {
        self.before(node.colon(), &[Token::SPACE]);
        self.after(node.colon(), &[Token::brk(BreakKind::OPEN, 1), Token::OPEN]);
        let last_token = node.designated_types().last_token();
        self.after(
            last_token.or(node.last_token()),
            &[Token::brk(BreakKind::CLOSE, 0), Token::Close],
        );
    }

    pub fn visit_designated_type(&mut self, node: DesignatedTypeSyntax<'a>) {
        self.after(node.leading_comma(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_enum_case_element(&mut self, node: EnumCaseElementSyntax<'a>) {
        self.after(node.trailing_comma(), &[Token::BREAK]);
        if let Some(clause) = node.parameter_clause() {
            self.arrange_parameter_clause(
                clause.left_paren(),
                clause.parameters(),
                clause.right_paren(),
                false,
            );
        }
        if let Some(initializer) = node.raw_value() {
            self.arrange_initializer_indentation(initializer);
        }
    }

    pub fn visit_objc_selector_piece_list(&mut self, node: ObjCSelectorPieceListSyntax<'a>) {
        self.insert_tokens(&[Token::brk(BreakKind::Same, 0)], node);
    }

    pub fn visit_precedence_group_decl(&mut self, node: PrecedenceGroupDeclSyntax<'a>) {
        self.after(node.precedencegroup_keyword(), &[Token::BREAK]);
        self.after(node.name(), &[Token::brk(BreakKind::Reset, 1)]);
        self.after(
            node.left_brace(),
            &[Token::break_newlines(
                BreakKind::OPEN,
                NewlineBehavior::SOFT,
            )],
        );
        self.before(node.right_brace(), &[Token::brk(BreakKind::CLOSE, 1)]);
    }

    pub fn visit_precedence_group_relation(&mut self, node: PrecedenceGroupRelationSyntax<'a>) {
        self.arrange_precedence_group_attribute(*node, node.colon());
    }

    pub fn visit_precedence_group_assignment(&mut self, node: PrecedenceGroupAssignmentSyntax<'a>) {
        self.arrange_precedence_group_attribute(*node, node.colon());
    }

    pub fn visit_precedence_group_name(&mut self, node: PrecedenceGroupNameSyntax<'a>) {
        self.after(node.trailing_comma(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_precedence_group_associativity(
        &mut self,
        node: PrecedenceGroupAssociativitySyntax<'a>,
    ) {
        self.arrange_precedence_group_attribute(*node, node.colon());
    }

    fn arrange_precedence_group_attribute(&mut self, node: Syntax<'a>, colon: TokenSyntax<'a>) {
        self.after(colon, &[Token::brk(BreakKind::OPEN, 1)]);
        self.after(
            node.last_token(),
            &[Token::break_newlines(
                BreakKind::CLOSE,
                NewlineBehavior::SOFT,
            )],
        );
    }

    pub fn visit_generic_parameter_clause(&mut self, node: GenericParameterClauseSyntax<'a>) {
        let consistency = self.argument_list_consistency();
        self.arrange_delimiters(node.left_angle(), node.right_angle(), consistency);
    }

    pub fn visit_generic_parameter_list(&mut self, node: GenericParameterListSyntax<'a>) {
        self.mark_comma_delimited_region(
            node,
            GenericParameterSyntax::trailing_comma,
            |last| match last.inherited_type() {
                Some(inherited_type) => *inherited_type,
                None => *last.name(),
            },
            false,
        );
    }

    pub fn visit_primary_associated_type_clause(
        &mut self,
        node: PrimaryAssociatedTypeClauseSyntax<'a>,
    ) {
        let consistency = self.argument_list_consistency();
        self.arrange_delimiters(node.left_angle(), node.right_angle(), consistency);
    }

    pub fn visit_generic_parameter(&mut self, node: GenericParameterSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.after(node.specifier(), &[Token::BREAK]);
        self.after(node.colon(), &[Token::BREAK]);
        self.close_list_element(*node, node.trailing_comma());
    }

    pub fn visit_primary_associated_type(&mut self, node: PrimaryAssociatedTypeSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.close_list_element(*node, node.trailing_comma());
    }

    pub fn visit_import_decl(&mut self, node: ImportDeclSyntax<'a>) {
        self.before(
            node.first_token(),
            &[Token::PrinterControl(PrinterControlKind::DisableBreaking {
                allow_discretionary: false,
            })],
        );
        self.arrange_attribute_list(node.attributes(), false);
        self.after(node.import_keyword(), &[Token::SPACE]);
        self.after(node.import_kind_specifier(), &[Token::SPACE]);
        self.after(
            node.last_token(),
            &[Token::PrinterControl(PrinterControlKind::EnableBreaking)],
        );
    }

    pub fn visit_decl_modifier(&mut self, node: DeclModifierSyntax<'a>) {
        let break_or_space = if node.name().is_keyword(Keyword::Async) {
            Token::SPACE
        } else {
            Token::BREAK
        };
        self.after(node.last_token(), &[break_or_space]);
    }

    pub fn visit_function_signature(&mut self, node: FunctionSignatureSyntax<'a>) {
        let arrow = node.return_clause().map(|clause| clause.arrow());
        self.before(arrow, &[Token::BREAK]);
    }

    pub fn visit_variable_decl(&mut self, node: VariableDeclSyntax<'a>) {
        self.arrange_declaration_attributes(node.attributes());
        let bindings = node.bindings();
        if bindings.len() == 1 {
            self.after(node.binding_specifier(), &[Token::SPACE]);
            return;
        }
        self.after(node.binding_specifier(), &[Token::brk(BreakKind::OPEN, 1)]);
        for binding in bindings.iter() {
            self.before(binding.first_token(), &[Token::OPEN]);
            self.after(binding.trailing_comma(), &[Token::brk(BreakKind::Same, 1)]);
            self.after(binding.last_token(), &[Token::Close]);
        }
        self.after(node.last_token(), &[Token::brk(BreakKind::CLOSE, 0)]);
    }

    pub fn visit_pattern_binding(&mut self, node: PatternBindingSyntax<'a>) {
        let type_annotation = node.type_annotation();
        let mut close_after_token = None;
        if let Some(type_annotation) = type_annotation {
            self.after(
                type_annotation.colon(),
                &[Token::break_newlines(CONTINUATION, LAST_RESORT)],
            );
            close_after_token = type_annotation.last_token();
        }
        if let Some(initializer) = node.initializer() {
            self.arrange_initializer_indentation(initializer);
            close_after_token = initializer.last_token();
            let expression = initializer.value();
            if is_groupable_right_hand_side(expression) {
                self.before(expression.first_token(), &[Token::OPEN]);
                self.after(expression.last_token(), &[Token::Close]);
            }
        }

        if let Some(accessor_block) = node.accessor_block() {
            self.arrange_accessor_block(accessor_block);
        } else if let Some(trailing_comma) = node.trailing_comma() {
            close_after_token = Some(trailing_comma);
            self.closing_delimiter_tokens.insert(trailing_comma.id());
        }

        if type_annotation.is_some() {
            self.after(close_after_token, &[Token::brk(BreakKind::CLOSE, 0)]);
        }
    }

    pub fn visit_optional_binding_condition(&mut self, node: OptionalBindingConditionSyntax<'a>) {
        self.after(node.binding_specifier(), &[Token::BREAK]);
        if let Some(type_annotation) = node.type_annotation() {
            self.arrange_type_annotation_continuation(type_annotation);
        }
        if let Some(initializer) = node.initializer() {
            self.arrange_initializer_indentation(initializer);
        }
    }

    pub fn arrange_type_annotation_continuation(
        &mut self,
        type_annotation: TypeAnnotationSyntax<'a>,
    ) {
        self.after(
            type_annotation.colon(),
            &[Token::break_newlines(CONTINUATION, LAST_RESORT)],
        );
        self.after(type_annotation.last_token(), &[Token::brk(LOOSE_CLOSE, 0)]);
    }

    pub fn visit_inherited_type(&mut self, node: InheritedTypeSyntax<'a>) {
        self.after(node.trailing_comma(), &[Token::brk(BreakKind::Same, 1)]);
    }

    pub fn visit_type_alias_decl(&mut self, node: TypeAliasDeclSyntax<'a>) {
        self.arrange_declaration_attributes(node.attributes());
        self.after(node.typealias_keyword(), &[Token::BREAK]);
        if let Some(clause) = node.generic_where_clause() {
            self.open_generic_where_clause(clause);
            self.after(node.last_token(), &[Token::Close]);
        }
    }

    pub fn visit_associated_type_decl(&mut self, node: AssociatedTypeDeclSyntax<'a>) {
        self.arrange_declaration_attributes(node.attributes());
        self.after(node.associatedtype_keyword(), &[Token::BREAK]);
        if let Some(clause) = node.generic_where_clause() {
            self.open_generic_where_clause(clause);
            self.after(node.last_token(), &[Token::Close]);
        }
    }

    pub fn visit_type_initializer_clause(&mut self, node: TypeInitializerClauseSyntax<'a>) {
        self.before(node.equal(), &[Token::SPACE]);
        self.after(node.equal(), &[Token::BREAK]);
    }

    pub fn visit_initializer_clause(&mut self, node: InitializerClauseSyntax<'a>) {
        self.before(node.equal(), &[Token::SPACE]);
        let needs_break = node.parent().is_some_and(|parent| {
            !matches!(
                parent.kind(),
                SyntaxKind::PatternBinding
                    | SyntaxKind::OptionalBindingCondition
                    | SyntaxKind::EnumCaseElement
            )
        });
        if needs_break {
            self.after(node.equal(), &[Token::BREAK]);
        }
    }

    pub fn visit_generic_where_clause(&mut self, node: GenericWhereClauseSyntax<'a>) {
        self.after(node.where_keyword(), &[Token::brk(BreakKind::OPEN, 1)]);
        self.after(node.last_token(), &[Token::brk(BreakKind::CLOSE, 0)]);
        let requirements = node.requirements();
        let consistency = self.generic_requirement_list_consistency();
        self.before(requirements.first_token(), &[Token::Open(consistency)]);
        self.after(requirements.last_token(), &[Token::Close]);
    }

    pub fn visit_generic_requirement(&mut self, node: GenericRequirementSyntax<'a>) {
        self.before(node.first_token(), &[Token::OPEN]);
        self.close_list_element(*node, node.trailing_comma());
    }

    pub fn visit_same_type_requirement(&mut self, node: SameTypeRequirementSyntax<'a>) {
        self.before(node.equal(), &[Token::BREAK]);
        self.after(node.equal(), &[Token::SPACE]);
    }

    pub fn visit_conformance_requirement(&mut self, node: ConformanceRequirementSyntax<'a>) {
        self.after(node.colon(), &[Token::BREAK]);
    }

    pub fn visit_inheritance_clause(&mut self, node: InheritanceClauseSyntax<'a>) {
        let types = node.inherited_types();
        self.before(
            types.first_token(),
            &[Token::OPEN, Token::brk(BreakKind::OPEN, 1)],
        );
        self.after(
            types.last_token(),
            &[Token::brk(BreakKind::CLOSE, 0), Token::Close],
        );
    }
}
