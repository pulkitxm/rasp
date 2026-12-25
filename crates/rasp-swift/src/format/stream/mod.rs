mod arrange;
mod comment_moving;
mod contextual;
mod declarations;
mod emit;
mod expressions;
mod ignore;
mod stacking;
mod statements;
mod token_table;
mod trivia;
mod types;

use rustc_hash::{FxHashMap, FxHashSet};

use super::config::Configuration;
use super::context::{Context, Repair};
use super::token::{BreakKind, NewlineBehavior, OpenBreakKind, Token};
use crate::syntax::*;
use comment_moving::CommentMovingRewriter;
use token_table::TokenTable;

const LOOSE_CLOSE: BreakKind = BreakKind::Close { must_break: false };
const CONTINUATION: BreakKind = BreakKind::Open(OpenBreakKind::Continuation);
const LAST_RESORT: NewlineBehavior = NewlineBehavior::Elective {
    ignores_discretionary: true,
};

pub fn token_stream<'a>(context: &Context<'a>, node: Syntax<'a>) -> Vec<Token<'a>> {
    let comments_moved = CommentMovingRewriter.visit(node);
    TokenStreamCreator::new(context, comments_moved).make_stream(comments_moved)
}

struct TokenStreamCreator<'a> {
    config: &'a Configuration,
    repairs: &'static [Repair],
    tokens: Vec<Token<'a>>,
    before: Vec<Vec<Token<'a>>>,
    after_reversed: Vec<Vec<Token<'a>>>,
    table: TokenTable<'a>,
    last_break_index: Option<usize>,
    can_merge_newlines_into_last_break: bool,
    pending_multiline_string_break_kinds: FxHashMap<u32, BreakKind>,
    ignored_tokens: FxHashSet<u32>,
    pre_visited_exprs: FxHashSet<u32>,
    root_exprs: FxHashSet<u32>,
    closing_delimiter_tokens: FxHashSet<u32>,
    forced_breaking_closures: FxHashSet<u32>,
}

macro_rules! visit_nodes {
    ($self:ident, $node:ident; $($kind:ident $name:ident $method:ident;)*) => {
        match $node.kind() {
            $(SyntaxKind::$kind => $self.$method($name::cast_unchecked($node)),)*
            _ => {}
        }
    };
}

impl<'a> SyntaxVisitor<'a> for TokenStreamCreator<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        match node.kind() {
            SyntaxKind::Token => self.visit_token(TokenSyntax::cast_unchecked(node)),
            SyntaxKind::ExpressionSegment => {
                self.visit_expression_segment(ExpressionSegmentSyntax::cast_unchecked(node))
            }
            SyntaxKind::StringSegment => {
                self.visit_string_segment(StringSegmentSyntax::cast_unchecked(node))
            }
            SyntaxKind::StringLiteralExpr => {
                self.visit_string_literal_expr(StringLiteralExprSyntax::cast_unchecked(node))
            }
            SyntaxKind::SourceFile => {
                self.visit_source_file(SourceFileSyntax::cast_unchecked(node))
            }
            SyntaxKind::MemberBlockItem => {
                self.visit_member_block_item(MemberBlockItemSyntax::cast_unchecked(node))
            }
            SyntaxKind::CodeBlockItem => {
                self.visit_code_block_item(CodeBlockItemSyntax::cast_unchecked(node))
            }
            _ => {
                self.visit_enclosing_node(node);
                VisitorContinueKind::VisitChildren
            }
        }
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if matches!(
            node.kind(),
            SyntaxKind::MemberAccessExpr
                | SyntaxKind::PostfixIfConfigExpr
                | SyntaxKind::FunctionCallExpr
                | SyntaxKind::SubscriptCallExpr
        ) {
            self.clear_contextual_break_state(node);
        }
    }
}

impl<'a> TokenStreamCreator<'a> {
    fn new(context: &Context<'a>, root: Syntax<'a>) -> Self {
        let node_count = root.raw().node_count as usize;
        Self {
            config: context.config,
            repairs: context.repairs,
            tokens: Vec::new(),
            before: vec![Vec::new(); node_count],
            after_reversed: vec![Vec::new(); node_count],
            table: TokenTable::new(root.raw()),
            last_break_index: None,
            can_merge_newlines_into_last_break: false,
            pending_multiline_string_break_kinds: FxHashMap::default(),
            ignored_tokens: FxHashSet::default(),
            pre_visited_exprs: FxHashSet::default(),
            root_exprs: FxHashSet::default(),
            closing_delimiter_tokens: FxHashSet::default(),
            forced_breaking_closures: FxHashSet::default(),
        }
    }

    fn make_stream(mut self, root: Syntax<'a>) -> Vec<Token<'a>> {
        walk(&mut self, root);
        self.tokens
    }

    fn before(&mut self, token: impl Into<Option<TokenSyntax<'a>>>, tokens: &[Token<'a>]) {
        if let Some(token) = token.into()
            && let Some(before) = tokens_at(&mut self.before, token)
        {
            before.extend_from_slice(tokens);
        }
    }

    fn after(&mut self, token: impl Into<Option<TokenSyntax<'a>>>, tokens: &[Token<'a>]) {
        if let Some(token) = token.into()
            && let Some(after) = tokens_at(&mut self.after_reversed, token)
        {
            after.extend(tokens.iter().rev().cloned());
        }
    }

    fn mark_closing_delimiter(&mut self, token: Option<TokenSyntax<'a>>) {
        self.closing_delimiter_tokens
            .extend(token.map(|token| token.id()));
    }

    fn insert_tokens<C: SyntaxCollection<'a>>(&mut self, tokens: &[Token<'a>], collection: C) {
        for element in drop_last(collection) {
            self.after(element.syntax().last_token(), tokens);
        }
    }

    fn visit_enclosing_node(&mut self, node: Syntax<'a>) {
        visit_nodes! { self, node;
            ClassDecl ClassDeclSyntax visit_class_decl;
            ActorDecl ActorDeclSyntax visit_actor_decl;
            StructDecl StructDeclSyntax visit_struct_decl;
            EnumDecl EnumDeclSyntax visit_enum_decl;
            ProtocolDecl ProtocolDeclSyntax visit_protocol_decl;
            ExtensionDecl ExtensionDeclSyntax visit_extension_decl;
            MacroDecl MacroDeclSyntax visit_macro_decl;
            FunctionDecl FunctionDeclSyntax visit_function_decl;
            InitializerDecl InitializerDeclSyntax visit_initializer_decl;
            DeinitializerDecl DeinitializerDeclSyntax visit_deinitializer_decl;
            SubscriptDecl SubscriptDeclSyntax visit_subscript_decl;
            AccessorEffectSpecifiers AccessorEffectSpecifiersSyntax visit_accessor_effect_specifiers;
            FunctionEffectSpecifiers FunctionEffectSpecifiersSyntax visit_function_effect_specifiers;
            TypeEffectSpecifiers TypeEffectSpecifiersSyntax visit_type_effect_specifiers;
            AccessorDeclList AccessorDeclListSyntax visit_accessor_decl_list;
            AccessorDecl AccessorDeclSyntax visit_accessor_decl;
            LabeledStmt LabeledStmtSyntax visit_labeled_stmt;
            IfExpr IfExprSyntax visit_if_expr;
            GuardStmt GuardStmtSyntax visit_guard_stmt;
            ForStmt ForStmtSyntax visit_for_stmt;
            WhileStmt WhileStmtSyntax visit_while_stmt;
            RepeatStmt RepeatStmtSyntax visit_repeat_stmt;
            DoStmt DoStmtSyntax visit_do_stmt;
            CatchClause CatchClauseSyntax visit_catch_clause;
            DeferStmt DeferStmtSyntax visit_defer_stmt;
            BreakStmt BreakStmtSyntax visit_break_stmt;
            ReturnStmt ReturnStmtSyntax visit_return_stmt;
            ThrowStmt ThrowStmtSyntax visit_throw_stmt;
            ContinueStmt ContinueStmtSyntax visit_continue_stmt;
            SwitchExpr SwitchExprSyntax visit_switch_expr;
            SwitchCase SwitchCaseSyntax visit_switch_case;
            SwitchCaseLabel SwitchCaseLabelSyntax visit_switch_case_label;
            YieldStmt YieldStmtSyntax visit_yield_stmt;
            DeclNameArguments DeclNameArgumentsSyntax visit_decl_name_arguments;
            TupleExpr TupleExprSyntax visit_tuple_expr;
            ArrayExpr ArrayExprSyntax visit_array_expr;
            ArrayElementList ArrayElementListSyntax visit_array_element_list;
            DictionaryExpr DictionaryExprSyntax visit_dictionary_expr;
            DictionaryElementList DictionaryElementListSyntax visit_dictionary_element_list;
            DictionaryType DictionaryTypeSyntax visit_dictionary_type;
            MemberAccessExpr ExprSyntax pre_visit_inserting_contextual_breaks;
            PostfixIfConfigExpr ExprSyntax pre_visit_inserting_contextual_breaks;
            FunctionCallExpr FunctionCallExprSyntax visit_function_call_expr;
            MultipleTrailingClosureElement MultipleTrailingClosureElementSyntax visit_multiple_trailing_closure_element;
            ClosureExpr ClosureExprSyntax visit_closure_expr;
            ClosureShorthandParameter ClosureShorthandParameterSyntax visit_closure_shorthand_parameter;
            ClosureSignature ClosureSignatureSyntax visit_closure_signature;
            ClosureCaptureClause ClosureCaptureClauseSyntax visit_closure_capture_clause;
            ClosureCaptureList ClosureCaptureListSyntax visit_closure_capture_list;
            ClosureCapture ClosureCaptureSyntax visit_closure_capture;
            SubscriptCallExpr SubscriptCallExprSyntax visit_subscript_call_expr;
            MacroExpansionDecl MacroExpansionDeclSyntax visit_macro_expansion_decl;
            MacroExpansionExpr MacroExpansionExprSyntax visit_macro_expansion_expr;
            ClosureParameterClause ClosureParameterClauseSyntax visit_closure_parameter_clause;
            FunctionParameterClause FunctionParameterClauseSyntax visit_function_parameter_clause;
            FunctionParameterList FunctionParameterListSyntax visit_function_parameter_list;
            EnumCaseParameterList EnumCaseParameterListSyntax visit_enum_case_parameter_list;
            LabeledExprList LabeledExprListSyntax visit_labeled_expr_list;
            ClosureParameter ClosureParameterSyntax visit_closure_parameter;
            EnumCaseParameter EnumCaseParameterSyntax visit_enum_case_parameter;
            FunctionParameter FunctionParameterSyntax visit_function_parameter;
            ReturnClause ReturnClauseSyntax visit_return_clause;
            IfConfigDecl IfConfigDeclSyntax visit_if_config_decl;
            IfConfigClause IfConfigClauseSyntax visit_if_config_clause;
            MemberBlockItemList MemberBlockItemListSyntax visit_member_block_item_list;
            EnumCaseDecl EnumCaseDeclSyntax visit_enum_case_decl;
            OperatorDecl OperatorDeclSyntax visit_operator_decl;
            OperatorPrecedenceAndTypes OperatorPrecedenceAndTypesSyntax visit_operator_precedence_and_types;
            DesignatedType DesignatedTypeSyntax visit_designated_type;
            EnumCaseElement EnumCaseElementSyntax visit_enum_case_element;
            ObjCSelectorPieceList ObjCSelectorPieceListSyntax visit_objc_selector_piece_list;
            PrecedenceGroupDecl PrecedenceGroupDeclSyntax visit_precedence_group_decl;
            PrecedenceGroupRelation PrecedenceGroupRelationSyntax visit_precedence_group_relation;
            PrecedenceGroupAssignment PrecedenceGroupAssignmentSyntax visit_precedence_group_assignment;
            PrecedenceGroupName PrecedenceGroupNameSyntax visit_precedence_group_name;
            PrecedenceGroupAssociativity PrecedenceGroupAssociativitySyntax visit_precedence_group_associativity;
            CodeBlockItemList CodeBlockItemListSyntax visit_code_block_item_list;
            GenericParameterClause GenericParameterClauseSyntax visit_generic_parameter_clause;
            GenericParameterList GenericParameterListSyntax visit_generic_parameter_list;
            InlineArrayType InlineArrayTypeSyntax visit_inline_array_type;
            PrimaryAssociatedTypeClause PrimaryAssociatedTypeClauseSyntax visit_primary_associated_type_clause;
            TupleType TupleTypeSyntax visit_tuple_type;
            TupleTypeElement TupleTypeElementSyntax visit_tuple_type_element;
            FunctionType FunctionTypeSyntax visit_function_type;
            GenericArgumentClause GenericArgumentClauseSyntax visit_generic_argument_clause;
            TuplePattern TuplePatternSyntax visit_tuple_pattern;
            TuplePatternElementList TuplePatternElementListSyntax visit_tuple_pattern_element_list;
            TryExpr TryExprSyntax visit_try_expr;
            AwaitExpr AwaitExprSyntax visit_await_expr;
            UnsafeExpr UnsafeExprSyntax visit_unsafe_expr;
            BorrowExpr BorrowExprSyntax visit_borrow_expr;
            Attribute AttributeSyntax visit_attribute;
            AvailabilityArgumentList AvailabilityArgumentListSyntax visit_availability_argument_list;
            OriginallyDefinedInAttributeArguments OriginallyDefinedInAttributeArgumentsSyntax visit_originally_defined_in_attribute_arguments;
            DocumentationAttributeArgument DocumentationAttributeArgumentSyntax visit_documentation_attribute_argument;
            AvailabilityLabeledArgument AvailabilityLabeledArgumentSyntax visit_availability_labeled_argument;
            PlatformVersionItemList PlatformVersionItemListSyntax visit_platform_version_item_list;
            PlatformVersion PlatformVersionSyntax visit_platform_version;
            EffectsAttributeArgumentList EffectsAttributeArgumentListSyntax visit_effects_attribute_argument_list;
            BackDeployedAttributeArguments BackDeployedAttributeArgumentsSyntax visit_back_deployed_attribute_arguments;
            ConditionElement ConditionElementSyntax visit_condition_element;
            ImportDecl ImportDeclSyntax visit_import_decl;
            KeyPathExpr KeyPathExprSyntax visit_key_path_expr;
            KeyPathComponent KeyPathComponentSyntax visit_key_path_component;
            KeyPathSubscriptComponent KeyPathSubscriptComponentSyntax visit_key_path_subscript_component;
            TernaryExpr TernaryExprSyntax visit_ternary_expr;
            WhereClause WhereClauseSyntax visit_where_clause;
            DeclModifier DeclModifierSyntax visit_decl_modifier;
            FunctionSignature FunctionSignatureSyntax visit_function_signature;
            InfixOperatorExpr InfixOperatorExprSyntax visit_infix_operator_expr;
            AsExpr AsExprSyntax visit_as_expr;
            IsExpr IsExprSyntax visit_is_expr;
            ArrowExpr ArrowExprSyntax visit_arrow_expr;
            VariableDecl VariableDeclSyntax visit_variable_decl;
            PatternBinding PatternBindingSyntax visit_pattern_binding;
            InheritedType InheritedTypeSyntax visit_inherited_type;
            IsTypePattern IsTypePatternSyntax visit_is_type_pattern;
            TypeAliasDecl TypeAliasDeclSyntax visit_type_alias_decl;
            TypeInitializerClause TypeInitializerClauseSyntax visit_type_initializer_clause;
            AttributedType AttributedTypeSyntax visit_attributed_type;
            TypeAnnotation TypeAnnotationSyntax visit_type_annotation;
            SomeOrAnyType SomeOrAnyTypeSyntax visit_some_or_any_type;
            GenericArgument GenericArgumentSyntax visit_generic_argument;
            GenericParameter GenericParameterSyntax visit_generic_parameter;
            PrimaryAssociatedType PrimaryAssociatedTypeSyntax visit_primary_associated_type;
            PackElementExpr PackElementExprSyntax visit_pack_element_expr;
            PackElementType PackElementTypeSyntax visit_pack_element_type;
            PackExpansionExpr PackExpansionExprSyntax visit_pack_expansion_expr;
            PackExpansionType PackExpansionTypeSyntax visit_pack_expansion_type;
            ValueBindingPattern ValueBindingPatternSyntax visit_value_binding_pattern;
            InitializerClause InitializerClauseSyntax visit_initializer_clause;
            SimpleStringLiteralExpr SimpleStringLiteralExprSyntax visit_simple_string_literal_expr;
            AssociatedTypeDecl AssociatedTypeDeclSyntax visit_associated_type_decl;
            GenericWhereClause GenericWhereClauseSyntax visit_generic_where_clause;
            GenericRequirement GenericRequirementSyntax visit_generic_requirement;
            SameTypeRequirement SameTypeRequirementSyntax visit_same_type_requirement;
            ConformanceRequirement ConformanceRequirementSyntax visit_conformance_requirement;
            TuplePatternElement TuplePatternElementSyntax visit_tuple_pattern_element;
            MemberType MemberTypeSyntax visit_member_type;
            ConsumeExpr ConsumeExprSyntax visit_consume_expr;
            CopyExpr CopyExprSyntax visit_copy_expr;
            DiscardStmt DiscardStmtSyntax visit_discard_stmt;
            InheritanceClause InheritanceClauseSyntax visit_inheritance_clause;
            CompositionTypeElement CompositionTypeElementSyntax visit_composition_type_element;
            MatchingPatternCondition MatchingPatternConditionSyntax visit_matching_pattern_condition;
            OptionalBindingCondition OptionalBindingConditionSyntax visit_optional_binding_condition;
            DifferentiableAttributeArguments DifferentiableAttributeArgumentsSyntax visit_differentiable_attribute_arguments;
            DifferentiabilityArguments DifferentiabilityArgumentsSyntax visit_differentiability_arguments;
            DifferentiabilityArgument DifferentiabilityArgumentSyntax visit_differentiability_argument;
            DerivativeAttributeArguments DerivativeAttributeArgumentsSyntax visit_derivative_attribute_arguments;
            DifferentiabilityWithRespectToArgument DifferentiabilityWithRespectToArgumentSyntax visit_differentiability_with_respect_to_argument;
        }
    }
}

fn tokens_at<'t, 'a>(
    tokens: &'t mut [Vec<Token<'a>>],
    token: TokenSyntax<'a>,
) -> Option<&'t mut Vec<Token<'a>>> {
    let found = tokens.get_mut(token.id() as usize);
    if found.is_none() {
        token.arena().report_broken_tree();
    }
    found
}

fn drop_last<'a, C: SyntaxCollection<'a>>(collection: C) -> impl Iterator<Item = C::Element> {
    collection.iter().take(collection.len().saturating_sub(1))
}
