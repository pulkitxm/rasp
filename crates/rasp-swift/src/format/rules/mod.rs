mod always_use_literal_for_empty_collection_init;
mod do_not_use_semicolons;
mod file_scoped_declaration_privacy;
mod fully_indirect_enum;
mod group_numeric_literals;
mod no_access_level_on_extension_declaration;
mod no_assignment_in_expressions;
mod no_cases_with_only_fallthrough;
mod no_empty_lines_opening_closing_braces;
mod no_empty_trailing_closure_parentheses;
mod no_labels_in_case_patterns;
mod no_parens_around_conditions;
mod no_void_return_on_function_signature;
mod omit_explicit_returns;
mod one_case_per_line;
mod one_variable_declaration_per_line;
mod ordered_imports;
mod return_void_instead_of_empty_tuple;
#[cfg(test)]
mod testing;
mod use_early_exits;
mod use_explicit_nil_check_in_conditions;
mod use_let_in_every_bound_case_variable;
mod use_shorthand_type_names;
mod use_single_line_property_getter;
mod use_triple_slash_for_documentation_comments;
mod use_where_clauses_in_for_loops;

use super::context::Context;
use crate::syntax::{Raw, Syntax, SyntaxRewriter, TriviaPiece};
use always_use_literal_for_empty_collection_init::AlwaysUseLiteralForEmptyCollectionInit;
pub use do_not_use_semicolons::DoNotUseSemicolons;
use file_scoped_declaration_privacy::FileScopedDeclarationPrivacy;
use fully_indirect_enum::FullyIndirectEnum;
use group_numeric_literals::GroupNumericLiterals;
use no_access_level_on_extension_declaration::NoAccessLevelOnExtensionDeclaration;
use no_assignment_in_expressions::NoAssignmentInExpressions;
use no_cases_with_only_fallthrough::NoCasesWithOnlyFallthrough;
use no_empty_lines_opening_closing_braces::NoEmptyLinesOpeningClosingBraces;
use no_empty_trailing_closure_parentheses::NoEmptyTrailingClosureParentheses;
use no_labels_in_case_patterns::NoLabelsInCasePatterns;
pub use no_parens_around_conditions::NoParensAroundConditions;
use no_void_return_on_function_signature::NoVoidReturnOnFunctionSignature;
use omit_explicit_returns::OmitExplicitReturns;
use one_case_per_line::OneCasePerLine;
use one_variable_declaration_per_line::OneVariableDeclarationPerLine;
use ordered_imports::OrderedImports;
use return_void_instead_of_empty_tuple::ReturnVoidInsteadOfEmptyTuple;
use use_early_exits::UseEarlyExits;
use use_explicit_nil_check_in_conditions::UseExplicitNilCheckInConditions;
use use_let_in_every_bound_case_variable::UseLetInEveryBoundCaseVariable;
use use_shorthand_type_names::UseShorthandTypeNames;
use use_single_line_property_getter::UseSingleLinePropertyGetter;
use use_triple_slash_for_documentation_comments::UseTripleSlashForDocumentationComments;
use use_where_clauses_in_for_loops::UseWhereClausesInForLoops;

pub trait FormatRule<'a> {
    const NAME: &'static str;

    fn new(context: &'a Context<'a>) -> Self;

    fn context(&self) -> &'a Context<'a>;

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a>
    where
        Self: Sized,
    {
        self.visit_children(node)
    }
}

impl<'a, T: FormatRule<'a>> SyntaxRewriter<'a> for T {
    fn visit(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if self.context().should_format(Self::NAME, node) {
            self.visit_node(node)
        } else {
            node
        }
    }
}

type RuleFunction<'a> = fn(&'a Context<'a>, Syntax<'a>) -> Syntax<'a>;

pub fn rewrite<'a>(context: &'a Context<'a>, node: Syntax<'a>) -> Syntax<'a> {
    let rules: [RuleFunction<'a>; 25] = [
        apply_keeping_comments::<AlwaysUseLiteralForEmptyCollectionInit<'_>>,
        apply_keeping_comments::<DoNotUseSemicolons<'_>>,
        apply_keeping_comments::<FileScopedDeclarationPrivacy<'_>>,
        apply_keeping_comments::<FullyIndirectEnum<'_>>,
        apply_keeping_comments::<GroupNumericLiterals<'_>>,
        apply_keeping_comments::<NoAccessLevelOnExtensionDeclaration<'_>>,
        apply_keeping_comments::<NoAssignmentInExpressions<'_>>,
        apply_keeping_comments::<NoCasesWithOnlyFallthrough<'_>>,
        apply_keeping_comments::<NoEmptyLinesOpeningClosingBraces<'_>>,
        apply_keeping_comments::<NoEmptyTrailingClosureParentheses<'_>>,
        apply_keeping_comments::<NoLabelsInCasePatterns<'_>>,
        apply_keeping_comments::<NoParensAroundConditions<'_>>,
        apply_keeping_comments::<NoVoidReturnOnFunctionSignature<'_>>,
        apply_keeping_comments::<OmitExplicitReturns<'_>>,
        apply_keeping_comments::<OneCasePerLine<'_>>,
        apply_keeping_comments::<OneVariableDeclarationPerLine<'_>>,
        apply_keeping_comments::<OrderedImports<'_>>,
        apply_keeping_comments::<ReturnVoidInsteadOfEmptyTuple<'_>>,
        apply_keeping_comments::<UseEarlyExits<'_>>,
        apply_keeping_comments::<UseExplicitNilCheckInConditions<'_>>,
        apply_keeping_comments::<UseLetInEveryBoundCaseVariable<'_>>,
        apply_keeping_comments::<UseShorthandTypeNames<'_>>,
        apply_keeping_comments::<UseSingleLinePropertyGetter<'_>>,
        apply::<UseTripleSlashForDocumentationComments<'_>>,
        apply_keeping_comments::<UseWhereClausesInForLoops<'_>>,
    ];
    rules.iter().fold(node, |node, rule| rule(context, node))
}

fn apply<'a, T: FormatRule<'a>>(context: &'a Context<'a>, node: Syntax<'a>) -> Syntax<'a> {
    T::new(context).visit(node)
}

fn apply_keeping_comments<'a, T: FormatRule<'a>>(
    context: &'a Context<'a>,
    node: Syntax<'a>,
) -> Syntax<'a> {
    let rewritten = apply::<T>(context, node);
    if std::ptr::eq(node.raw(), rewritten.raw()) || keeps_comments(node.raw(), rewritten.raw()) {
        rewritten
    } else {
        node
    }
}

fn keeps_comments(before: Raw<'_>, after: Raw<'_>) -> bool {
    let mut remaining = sorted_comments(after).into_iter();
    sorted_comments(before)
        .into_iter()
        .all(|comment| remaining.any(|other| other == comment))
}

fn sorted_comments(root: Raw<'_>) -> Vec<&str> {
    let mut comments = Vec::new();
    collect_comments(root, &mut comments);
    comments.sort_unstable();
    comments
}

fn collect_comments<'a>(node: Raw<'a>, comments: &mut Vec<&'a str>) {
    if let Some(token) = node.token() {
        comments.extend(
            token
                .leading
                .iter()
                .chain(token.trailing)
                .filter_map(TriviaPiece::comment_text),
        );
        return;
    }
    for child in node.children().iter().flatten() {
        collect_comments(child, comments);
    }
}
