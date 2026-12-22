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
use crate::syntax::{Syntax, SyntaxRewriter};
use always_use_literal_for_empty_collection_init::AlwaysUseLiteralForEmptyCollectionInit;
use do_not_use_semicolons::DoNotUseSemicolons;
use file_scoped_declaration_privacy::FileScopedDeclarationPrivacy;
use fully_indirect_enum::FullyIndirectEnum;
use group_numeric_literals::GroupNumericLiterals;
use no_access_level_on_extension_declaration::NoAccessLevelOnExtensionDeclaration;
use no_assignment_in_expressions::NoAssignmentInExpressions;
use no_cases_with_only_fallthrough::NoCasesWithOnlyFallthrough;
use no_empty_lines_opening_closing_braces::NoEmptyLinesOpeningClosingBraces;
use no_empty_trailing_closure_parentheses::NoEmptyTrailingClosureParentheses;
use no_labels_in_case_patterns::NoLabelsInCasePatterns;
use no_parens_around_conditions::NoParensAroundConditions;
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
        apply::<AlwaysUseLiteralForEmptyCollectionInit<'_>>,
        apply::<DoNotUseSemicolons<'_>>,
        apply::<FileScopedDeclarationPrivacy<'_>>,
        apply::<FullyIndirectEnum<'_>>,
        apply::<GroupNumericLiterals<'_>>,
        apply::<NoAccessLevelOnExtensionDeclaration<'_>>,
        apply::<NoAssignmentInExpressions<'_>>,
        apply::<NoCasesWithOnlyFallthrough<'_>>,
        apply::<NoEmptyLinesOpeningClosingBraces<'_>>,
        apply::<NoEmptyTrailingClosureParentheses<'_>>,
        apply::<NoLabelsInCasePatterns<'_>>,
        apply::<NoParensAroundConditions<'_>>,
        apply::<NoVoidReturnOnFunctionSignature<'_>>,
        apply::<OmitExplicitReturns<'_>>,
        apply::<OneCasePerLine<'_>>,
        apply::<OneVariableDeclarationPerLine<'_>>,
        apply::<OrderedImports<'_>>,
        apply::<ReturnVoidInsteadOfEmptyTuple<'_>>,
        apply::<UseEarlyExits<'_>>,
        apply::<UseExplicitNilCheckInConditions<'_>>,
        apply::<UseLetInEveryBoundCaseVariable<'_>>,
        apply::<UseShorthandTypeNames<'_>>,
        apply::<UseSingleLinePropertyGetter<'_>>,
        apply::<UseTripleSlashForDocumentationComments<'_>>,
        apply::<UseWhereClausesInForLoops<'_>>,
    ];
    rules.iter().fold(node, |node, rule| rule(context, node))
}

fn apply<'a, T: FormatRule<'a>>(context: &'a Context<'a>, node: Syntax<'a>) -> Syntax<'a> {
    T::new(context).visit(node)
}
