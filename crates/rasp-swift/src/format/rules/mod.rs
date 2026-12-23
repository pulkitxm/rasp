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
mod no_parens_around_conditions;
mod no_void_return_on_function_signature;
mod omit_explicit_returns;
mod one_case_per_line;
mod one_variable_declaration_per_line;
mod ordered_imports;
mod promise;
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
use crate::syntax::{Kinds, Raw, Syntax, SyntaxRewriter};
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
pub use no_parens_around_conditions::NoParensAroundConditions;
use no_void_return_on_function_signature::NoVoidReturnOnFunctionSignature;
use omit_explicit_returns::OmitExplicitReturns;
use one_case_per_line::OneCasePerLine;
use one_variable_declaration_per_line::OneVariableDeclarationPerLine;
use ordered_imports::OrderedImports;
use promise::{Promise, keeps_comments, keeps_words_of_comments};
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
    const PROMISE: Promise = Promise::SameWords;
    const CHANGES: Kinds;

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
    const WANTED: Kinds = T::CHANGES;

    fn visit(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if self.context().is_ignored(Self::NAME, node) {
            node
        } else {
            self.visit_node(node)
        }
    }
}

type RuleFunction<'a> = fn(&'a Context<'a>, Syntax<'a>) -> Syntax<'a>;

pub fn rewrite<'a>(context: &'a Context<'a>, node: Syntax<'a>) -> Syntax<'a> {
    let rules: [RuleFunction<'a>; 24] = [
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
        apply_to_comments::<UseTripleSlashForDocumentationComments<'_>>,
        apply::<UseWhereClausesInForLoops<'_>>,
    ];
    rules.iter().fold(node, |node, rule| rule(context, node))
}

fn apply<'a, T: FormatRule<'a>>(context: &'a Context<'a>, node: Syntax<'a>) -> Syntax<'a> {
    apply_checked::<T>(context, node, keeps_comments)
}

fn apply_to_comments<'a, T: FormatRule<'a>>(
    context: &'a Context<'a>,
    node: Syntax<'a>,
) -> Syntax<'a> {
    apply_checked::<T>(context, node, keeps_words_of_comments)
}

fn apply_checked<'a, T: FormatRule<'a>>(
    context: &'a Context<'a>,
    node: Syntax<'a>,
    keeps_comments: fn(Raw<'_>, Raw<'_>) -> bool,
) -> Syntax<'a> {
    if !context.is_enabled(T::NAME) {
        return node;
    }
    let rewritten = T::new(context).visit(node);
    let (before, after) = (node.raw(), rewritten.raw());
    if std::ptr::eq(before, after)
        || (keeps_comments(before, after) && T::PROMISE.is_kept(before, after))
    {
        rewritten
    } else {
        node
    }
}
