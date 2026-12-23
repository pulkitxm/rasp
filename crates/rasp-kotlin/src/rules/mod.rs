mod annotation;
mod annotation_ordering;
mod annotation_spacing;
mod argument_list_wrapping;
mod backing_property_naming;
mod binary_expression_wrapping;
mod blank_line_before_declaration;
mod blank_line_before_file_annotation;
mod blank_line_before_imports;
mod blank_line_before_package;
mod blank_line_between_when_conditions;
mod block_comment_initial_star_alignment;
mod call_expression_wrapping;
mod chain_method_continuation;
mod chain_wrapping;
mod class_naming;
mod class_signature;
mod colon_spacing;
mod comma_spacing;
mod comment_spacing;
mod comment_wrapping;
mod context_parameter_list_wrapping;
mod context_receiver_wrapping;
mod curly_spacing;
mod dot_spacing;
mod double_colon_spacing;
mod enum_entry_name_case;
mod enum_wrapping;
mod expression_operand_wrapping;
mod filename;
mod final_newline;
mod fun_keyword_spacing;
mod function_expression_body;
mod function_literal;
mod function_naming;
mod function_return_type_spacing;
mod function_signature;
mod function_start_of_body_spacing;
mod function_type_modifier_spacing;
mod function_type_reference_spacing;
mod if_else_bracing;
mod if_else_wrapping;
mod import_ordering;
mod indent;
mod kdoc;
mod kdoc_delimiter;
mod kdoc_wrapping;
mod keyword_spacing;
pub mod ktlint_suppression;
mod lambda_return;
mod max_line_length;
mod mixed_condition_operators;
mod modifier_list_spacing;
mod modifier_order;
mod multiline_expression_wrapping;
mod multiline_if_else;
mod multiline_loop;
mod no_blank_line_at_start_of_file;
mod no_blank_line_before_rbrace;
mod no_blank_line_in_list;
mod no_blank_lines_in_chained_method_calls;
mod no_consecutive_blank_lines;
mod no_consecutive_comments;
mod no_empty_class_body;
mod no_empty_file;
mod no_empty_first_line_in_class_body;
mod no_empty_first_line_in_method_block;
mod no_line_break_after_else;
mod no_line_break_before_assignment;
mod no_multi_spaces;
mod no_single_line_block_comment;
mod no_trailing_spaces;
mod no_unit_return;
mod no_unused_imports;
mod no_wildcard_imports;
mod nullable_type_spacing;
mod op_spacing;
mod package_name;
mod parameter_list_spacing;
mod parameter_list_wrapping;
mod parameter_wrapping;
mod paren_spacing;
mod property_naming;
mod property_wrapping;
mod range_spacing;
mod semicolon;
mod spacing_around_angle_brackets;
mod spacing_between_declarations_with_annotations;
mod spacing_between_declarations_with_comments;
mod spacing_between_function_name_and_opening_parenthesis;
mod square_brackets_spacing;
mod statement_wrapping;
pub mod string_template;
mod string_template_indent;
mod then_spacing;
mod trailing_comma_on_call_site;
mod trailing_comma_on_declaration_site;
mod try_catch_finally_spacing;
mod type_argument_comment;
mod type_argument_list_spacing;
mod type_parameter_comment;
mod type_parameter_list_spacing;
mod unary_op_spacing;
mod unnecessary_parentheses_before_trailing_lambda;
mod value_argument_comment;
mod value_parameter_comment;
mod when_entry_bracing;
mod wrapping;

use crate::engine::Rule;

#[expect(
    clippy::struct_excessive_bools,
    reason = "every flag is one property of a ktlint rule"
)]
pub struct Definition {
    pub id: &'static str,
    pub experimental: bool,
    pub official: bool,
    pub explicit: bool,
    pub ignores_suppressions: bool,
    pub make: fn() -> Box<dyn Rule>,
}

const PLAIN: Definition = Definition {
    id: "",
    experimental: false,
    official: false,
    explicit: false,
    ignores_suppressions: false,
    make: || Box::new(ktlint_suppression::KtlintSuppressionRule::default()),
};

pub const fn all() -> &'static [Definition] {
    ALL
}

#[expect(
    clippy::default_constructed_unit_structs,
    reason = "rules with and without state are made the same way"
)]
const ALL: &[Definition] = &[
    Definition {
        id: "internal:ktlint-suppression",
        ignores_suppressions: true,
        ..PLAIN
    },
    Definition {
        id: "standard:annotation",
        make: || Box::new(annotation::AnnotationRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:annotation-ordering",
        experimental: true,
        make: || Box::new(annotation_ordering::AnnotationOrderRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:annotation-spacing",
        make: || Box::new(annotation_spacing::AnnotationSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:argument-list-wrapping",
        make: || Box::new(argument_list_wrapping::ArgumentListWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:backing-property-naming",
        make: || Box::new(backing_property_naming::BackingPropertyNamingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:binary-expression-wrapping",
        make: || Box::new(binary_expression_wrapping::BinaryExpressionWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:blank-line-before-declaration",
        make: || Box::new(blank_line_before_declaration::BlankLineBeforeDeclarationRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:blank-line-before-file-annotation",
        experimental: true,
        make: || {
            Box::new(blank_line_before_file_annotation::BlankLineBeforeFileAnnotation::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:blank-line-before-imports",
        experimental: true,
        make: || Box::new(blank_line_before_imports::BlankLineBeforeImports::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:blank-line-before-package",
        experimental: true,
        make: || Box::new(blank_line_before_package::BlankLineBeforePackage::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:blank-line-between-when-conditions",
        make: || {
            Box::new(blank_line_between_when_conditions::BlankLineBetweenWhenConditions::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:block-comment-initial-star-alignment",
        make: || {
            Box::new(
                block_comment_initial_star_alignment::BlockCommentInitialStarAlignmentRule::default(
                ),
            )
        },
        ..PLAIN
    },
    Definition {
        id: "standard:call-expression-wrapping",
        experimental: true,
        make: || Box::new(call_expression_wrapping::CallExpressionWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:chain-method-continuation",
        official: true,
        make: || Box::new(chain_method_continuation::ChainMethodContinuationRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:chain-wrapping",
        make: || Box::new(chain_wrapping::ChainWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:class-naming",
        make: || Box::new(class_naming::ClassNamingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:class-signature",
        make: || Box::new(class_signature::ClassSignatureRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:colon-spacing",
        make: || Box::new(colon_spacing::SpacingAroundColonRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:comma-spacing",
        make: || Box::new(comma_spacing::SpacingAroundCommaRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:comment-spacing",
        make: || Box::new(comment_spacing::CommentSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:comment-wrapping",
        make: || Box::new(comment_wrapping::CommentWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:context-parameter-list-wrapping",
        make: || {
            Box::new(context_parameter_list_wrapping::ContextParameterListWrappingRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:context-receiver-wrapping",
        make: || Box::new(context_receiver_wrapping::ContextReceiverWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:curly-spacing",
        make: || Box::new(curly_spacing::SpacingAroundCurlyRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:dot-spacing",
        make: || Box::new(dot_spacing::SpacingAroundDotRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:double-colon-spacing",
        make: || Box::new(double_colon_spacing::SpacingAroundDoubleColonRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:enum-entry-name-case",
        make: || Box::new(enum_entry_name_case::EnumEntryNameCaseRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:enum-wrapping",
        make: || Box::new(enum_wrapping::EnumWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:expression-operand-wrapping",
        experimental: true,
        make: || Box::new(expression_operand_wrapping::ExpressionOperandWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:filename",
        make: || Box::new(filename::FilenameRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:final-newline",
        make: || Box::new(final_newline::FinalNewlineRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:fun-keyword-spacing",
        make: || Box::new(fun_keyword_spacing::FunKeywordSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:function-expression-body",
        make: || Box::new(function_expression_body::FunctionExpressionBodyRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:function-literal",
        make: || Box::new(function_literal::FunctionLiteralRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:function-naming",
        make: || Box::new(function_naming::FunctionNamingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:function-return-type-spacing",
        make: || Box::new(function_return_type_spacing::FunctionReturnTypeSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:function-signature",
        make: || Box::new(function_signature::FunctionSignatureRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:function-start-of-body-spacing",
        make: || {
            Box::new(function_start_of_body_spacing::FunctionStartOfBodySpacingRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:function-type-modifier-spacing",
        make: || {
            Box::new(function_type_modifier_spacing::FunctionTypeModifierSpacingRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:function-type-reference-spacing",
        make: || {
            Box::new(function_type_reference_spacing::FunctionTypeReferenceSpacingRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:if-else-bracing",
        official: true,
        make: || Box::new(if_else_bracing::IfElseBracingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:if-else-wrapping",
        official: true,
        make: || Box::new(if_else_wrapping::IfElseWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:import-ordering",
        make: || Box::new(import_ordering::ImportOrderingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:indent",
        make: || Box::new(indent::IndentationRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:kdoc",
        make: || Box::new(kdoc::KdocRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:kdoc-delimiter",
        experimental: true,
        official: true,
        make: || Box::new(kdoc_delimiter::KdocDelimiterRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:kdoc-wrapping",
        make: || Box::new(kdoc_wrapping::KdocWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:keyword-spacing",
        make: || Box::new(keyword_spacing::SpacingAroundKeywordRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:lambda-return",
        experimental: true,
        make: || Box::new(lambda_return::LambdaReturnRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:max-line-length",
        make: || Box::new(max_line_length::MaxLineLengthRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:mixed-condition-operators",
        make: || Box::new(mixed_condition_operators::MixedConditionOperatorsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:modifier-list-spacing",
        make: || Box::new(modifier_list_spacing::ModifierListSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:modifier-order",
        make: || Box::new(modifier_order::ModifierOrderRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:multiline-expression-wrapping",
        official: true,
        make: || {
            Box::new(multiline_expression_wrapping::MultilineExpressionWrappingRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:multiline-if-else",
        make: || Box::new(multiline_if_else::MultiLineIfElseRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:multiline-loop",
        make: || Box::new(multiline_loop::MultilineLoopRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-blank-line-at-start-of-file",
        experimental: true,
        make: || Box::new(no_blank_line_at_start_of_file::NoBlankLineAtStartOfFileRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-blank-line-before-rbrace",
        make: || Box::new(no_blank_line_before_rbrace::NoBlankLineBeforeRbraceRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-blank-line-in-list",
        official: true,
        make: || Box::new(no_blank_line_in_list::NoBlankLineInListRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-blank-lines-in-chained-method-calls",
        make: || {
            Box::new(no_blank_lines_in_chained_method_calls::NoBlankLinesInChainedMethodCallsRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:no-consecutive-blank-lines",
        make: || Box::new(no_consecutive_blank_lines::NoConsecutiveBlankLinesRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-consecutive-comments",
        official: true,
        make: || Box::new(no_consecutive_comments::NoConsecutiveCommentsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-empty-class-body",
        make: || Box::new(no_empty_class_body::NoEmptyClassBodyRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-empty-file",
        make: || Box::new(no_empty_file::NoEmptyFileRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-empty-first-line-in-class-body",
        official: true,
        make: || {
            Box::new(no_empty_first_line_in_class_body::NoEmptyFirstLineInClassBodyRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:no-empty-first-line-in-method-block",
        make: || {
            Box::new(
                no_empty_first_line_in_method_block::NoEmptyFirstLineInMethodBlockRule::default(),
            )
        },
        ..PLAIN
    },
    Definition {
        id: "standard:no-line-break-after-else",
        make: || Box::new(no_line_break_after_else::NoLineBreakAfterElseRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-line-break-before-assignment",
        make: || {
            Box::new(no_line_break_before_assignment::NoLineBreakBeforeAssignmentRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:no-multi-spaces",
        make: || Box::new(no_multi_spaces::NoMultipleSpacesRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-single-line-block-comment",
        official: true,
        make: || Box::new(no_single_line_block_comment::NoSingleLineBlockCommentRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-trailing-spaces",
        make: || Box::new(no_trailing_spaces::NoTrailingSpacesRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-unit-return",
        make: || Box::new(no_unit_return::NoUnitReturnRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-unused-imports",
        explicit: true,
        ignores_suppressions: true,
        make: || Box::new(no_unused_imports::NoUnusedImportsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:no-wildcard-imports",
        make: || Box::new(no_wildcard_imports::NoWildcardImportsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:nullable-type-spacing",
        make: || Box::new(nullable_type_spacing::NullableTypeSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:op-spacing",
        make: || Box::new(op_spacing::SpacingAroundOperatorsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:package-name",
        make: || Box::new(package_name::PackageNameRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:parameter-list-spacing",
        make: || Box::new(parameter_list_spacing::ParameterListSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:parameter-list-wrapping",
        make: || Box::new(parameter_list_wrapping::ParameterListWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:parameter-wrapping",
        make: || Box::new(parameter_wrapping::ParameterWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:paren-spacing",
        make: || Box::new(paren_spacing::SpacingAroundParensRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:property-naming",
        make: || Box::new(property_naming::PropertyNamingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:property-wrapping",
        make: || Box::new(property_wrapping::PropertyWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:range-spacing",
        make: || Box::new(range_spacing::SpacingAroundRangeOperatorRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:semicolon",
        make: || Box::new(semicolon::SemicolonRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:spacing-around-angle-brackets",
        make: || Box::new(spacing_around_angle_brackets::SpacingAroundAngleBracketsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:spacing-between-declarations-with-annotations",
        make: || {
            Box::new(spacing_between_declarations_with_annotations::SpacingBetweenDeclarationsWithAnnotationsRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:spacing-between-declarations-with-comments",
        make: || {
            Box::new(spacing_between_declarations_with_comments::SpacingBetweenDeclarationsWithCommentsRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:spacing-between-function-name-and-opening-parenthesis",
        make: || {
            Box::new(spacing_between_function_name_and_opening_parenthesis::SpacingBetweenFunctionNameAndOpeningParenthesisRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:square-brackets-spacing",
        make: || Box::new(square_brackets_spacing::SpacingAroundSquareBracketsRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:statement-wrapping",
        make: || Box::new(statement_wrapping::StatementWrappingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:string-template",
        make: || Box::new(string_template::StringTemplateRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:string-template-indent",
        official: true,
        make: || Box::new(string_template_indent::StringTemplateIndentRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:then-spacing",
        make: || Box::new(then_spacing::ThenSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:trailing-comma-on-call-site",
        make: || Box::new(trailing_comma_on_call_site::TrailingCommaOnCallSiteRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:trailing-comma-on-declaration-site",
        make: || {
            Box::new(
                trailing_comma_on_declaration_site::TrailingCommaOnDeclarationSiteRule::default(),
            )
        },
        ..PLAIN
    },
    Definition {
        id: "standard:try-catch-finally-spacing",
        official: true,
        make: || Box::new(try_catch_finally_spacing::TryCatchFinallySpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:type-argument-comment",
        make: || Box::new(type_argument_comment::TypeArgumentCommentRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:type-argument-list-spacing",
        make: || Box::new(type_argument_list_spacing::TypeArgumentListSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:type-parameter-comment",
        make: || Box::new(type_parameter_comment::TypeParameterCommentRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:type-parameter-list-spacing",
        make: || Box::new(type_parameter_list_spacing::TypeParameterListSpacingRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:unary-op-spacing",
        make: || Box::new(unary_op_spacing::SpacingAroundUnaryOperatorRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:unnecessary-parentheses-before-trailing-lambda",
        make: || {
            Box::new(unnecessary_parentheses_before_trailing_lambda::UnnecessaryParenthesesBeforeTrailingLambdaRule::default())
        },
        ..PLAIN
    },
    Definition {
        id: "standard:value-argument-comment",
        make: || Box::new(value_argument_comment::ValueArgumentCommentRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:value-parameter-comment",
        make: || Box::new(value_parameter_comment::ValueParameterCommentRule::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:when-entry-bracing",
        official: true,
        make: || Box::new(when_entry_bracing::WhenEntryBracing::default()),
        ..PLAIN
    },
    Definition {
        id: "standard:wrapping",
        make: || Box::new(wrapping::WrappingRule::default()),
        ..PLAIN
    },
];
