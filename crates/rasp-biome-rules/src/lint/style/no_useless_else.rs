use std::borrow::Cow;

use biome_analyze::{
    Ast, FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsStatement, AnyJsSwitchClause, JsBlockStatement, JsBreakStatement, JsIdentifierBinding,
    JsIfStatement, JsStatementList, JsSwitchStatement, JsSyntaxKind, JsSyntaxToken, T,
};
use biome_rowan::{
    AstNode, AstNodeList, BatchMutationExt, Direction, SyntaxNodeOptionExt, chain_trivia_pieces,
    trim_leading_trivia_pieces,
};
use biome_rule_options::no_useless_else::NoUselessElseOptions;

use crate::JsRuleAction;

declare_lint_rule! {
    /// Disallow `else` block when the `if` block breaks early.
    ///
    /// If an `if` block breaks early using a breaking statement (`return`, `break`, `continue`, or `throw`),
    /// then the `else` block becomes useless.
    /// Its contents can be placed outside of the block.
    ///
    /// If an `if` block breaks early using a breaking statement (`return`, `break`, `continue`, or `throw`),
    /// then the `else` block becomes unnecessary.
    /// This is because the content of the `else` block will never be executed in conjunction with the `if` block,
    /// as the breaking statement ensures the control flow exits the `if` block immediately.
    /// Therefore, the `else` block is redundant, and its content can be placed outside of the block,
    /// reducing the indentation level by one.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// while (x > 0) {
    ///     if (f(x)) {
    ///         break;
    ///     } else {
    ///         x++
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function f(x) {
    ///     if (x < 0) {
    ///         return 0;
    ///     } else {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// function f(x) {
    ///     if (x < 0) {
    ///         throw new RangeError();
    ///     } else {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         return 0;
    ///     }
    ///     return x;
    /// }
    /// ```
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         console.info("negative number");
    ///     } else if (x > 0) {
    ///         return x;
    ///     } else {
    ///         console.info("number 0");
    ///     }
    /// }
    /// ```
    pub NoUselessElse {
        version: "1.3.0",
        name: "noUselessElse",
        language: "js",
        sources: &[
            RuleSource::Eslint("no-else-return").inspired(),
            RuleSource::Clippy("redundant_else").inspired(),
        ],
        recommended: false,
        severity: Severity::Information,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for NoUselessElse {
    type Query = Ast<JsIfStatement>;
    type State = JsIfStatement;
    type Signals = Box<[Self::State]>;
    type Options = NoUselessElseOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let mut result = Vec::new();
        let if_stmt = ctx.query();
        // Check an `if` statement only once.
        if if_stmt.syntax().parent().kind() == Some(JsSyntaxKind::JS_ELSE_CLAUSE) {
            return result.into_boxed_slice();
        }
        let mut if_stmt = Cow::Borrowed(if_stmt);
        while let (Ok(if_consequent), Some(else_clause)) =
            (if_stmt.consequent(), if_stmt.else_clause())
        {
            // if the `if` statement doesn't break early, stop there
            if breaks_early(if_consequent).is_none() {
                break;
            }
            // Otherwise, report the `else` clause as useless
            result.push(if_stmt.into_owned());
            // And check the following `if` statement (if any)
            let Some(stmt) = else_clause
                .alternate()
                .ok()
                .and_then(|alternate| JsIfStatement::cast(alternate.into_syntax()))
            else {
                break;
            };
            if_stmt = Cow::Owned(stmt);
        }
        result.into_boxed_slice()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, if_stmt: &Self::State) -> Option<RuleDiagnostic> {
        let else_clause = if_stmt.else_clause()?;
        Some(RuleDiagnostic::new(
            rule_category!(),
            else_clause.range(),
            markup! {
                "This "<Emphasis>"else"</Emphasis>" clause is unnecessary."
            },
        )
        .note(markup! {
            "The previous branches break early, so the code in the "<Emphasis>"else"</Emphasis>" clause only runs when none of them matched. The clause adds a level of nesting without changing behavior."
        }))
    }

    fn action(ctx: &RuleContext<Self>, if_stmt: &Self::State) -> Option<JsRuleAction> {
        let else_clause = if_stmt.else_clause()?;
        if let Some(stmts_list) = if_stmt.parent::<JsStatementList>() {
            let else_alternative = else_clause.alternate().ok()?;
            let if_pos = stmts_list
                .iter()
                .position(|x| x.syntax() == if_stmt.syntax())?;
            let else_token = else_clause.else_token().ok()?;
            let first = first_token_of(&else_alternative)?;
            if runs_into(&else_token.prev_token()?, &first) {
                return None;
            }
            if let AnyJsStatement::JsBlockStatement(block) = &else_alternative
                && !can_be_unwrapped(block, &stmts_list)
            {
                return None;
            }
            let new_if_stmt = AnyJsStatement::from(if_stmt.clone().with_else_clause(None))
                .with_trailing_trivia_pieces(chain_trivia_pieces(
                    else_token.leading_trivia().pieces(),
                    trim_leading_trivia_pieces(else_token.trailing_trivia().pieces()),
                ))?;
            let prev_stmts = stmts_list.iter().take(if_pos).chain([new_if_stmt]);
            let next_stmts = stmts_list.iter().skip(if_pos + 1);
            // We collect the statements because `chain` is not able to produce an `ExactSizeIterator`.
            let new_stmts: Vec<_> =
                if let AnyJsStatement::JsBlockStatement(else_block_stmts) = else_alternative {
                    prev_stmts
                        .chain(else_block_stmts.statements().iter())
                        .chain(next_stmts)
                        .collect()
                } else {
                    prev_stmts
                        .chain([else_alternative])
                        .chain(next_stmts)
                        .collect()
                };
            let new_stmts_list = make::js_statement_list(new_stmts);
            let mut mutation = ctx.root().begin();
            mutation.replace_node_discard_trivia(stmts_list, new_stmts_list);
            return Some(JsRuleAction::new(
                ctx.metadata().action_category(ctx.category(), ctx.group()),
                ctx.metadata().applicability(),
                markup! { "Omit the "<Emphasis>"else"</Emphasis>" clause." }.to_owned(),
                mutation,
            ));
        }
        None
    }
}

fn first_token_of(statement: &AnyJsStatement) -> Option<JsSyntaxToken> {
    match statement {
        AnyJsStatement::JsBlockStatement(block) => block
            .statements()
            .syntax()
            .first_token()
            .or_else(|| block.r_curly_token().ok()),
        other => other.syntax().first_token(),
    }
}

fn runs_into(previous: &JsSyntaxToken, next: &JsSyntaxToken) -> bool {
    let ends_a_statement = previous.kind() == T![;]
        || previous
            .parent()
            .is_some_and(|parent| parent.kind() == JsSyntaxKind::JS_BLOCK_STATEMENT);
    !ends_a_statement
        && next
            .text_trimmed()
            .starts_with(['(', '[', '`', '+', '-', '*', '/'])
}

fn can_be_unwrapped(block: &JsBlockStatement, around: &JsStatementList) -> bool {
    let (Ok(opening), Ok(closing)) = (block.l_curly_token(), block.r_curly_token()) else {
        return false;
    };
    if opening.has_trailing_comments() || closing.has_leading_comments() {
        return false;
    }
    let is_joined = closing
        .prev_token()
        .zip(closing.next_token())
        .is_some_and(|(last, next)| last != opening && runs_into(&last, &next));
    if is_joined {
        return false;
    }
    let declared: Vec<JsSyntaxToken> = block
        .syntax()
        .descendants()
        .filter_map(JsIdentifierBinding::cast)
        .filter_map(|binding| binding.name_token().ok())
        .collect();
    if declared.is_empty() {
        return true;
    }
    let function = around
        .syntax()
        .ancestors()
        .find(|node| node.kind() == JsSyntaxKind::JS_FUNCTION_BODY)
        .and_then(|body| body.parent());
    let Some(scope) = function.or_else(|| around.syntax().ancestors().last()) else {
        return false;
    };
    let inside = block.syntax().text_trimmed_range();
    !scope
        .descendants_tokens(Direction::Next)
        .filter(|token| !inside.contains_range(token.text_trimmed_range()))
        .any(|token| {
            declared
                .iter()
                .any(|name| name.text_trimmed() == token.text_trimmed())
        })
}

#[derive(Debug, Copy, Clone, Default)]
struct ScopeMetadata {
    // We are inside a breakable structure
    is_breakable: bool,
}

fn is_left_by_break(switch_stmt: &JsSwitchStatement) -> bool {
    switch_stmt
        .syntax()
        .descendants()
        .filter_map(JsBreakStatement::cast)
        .filter(|stmt| stmt.label().is_none())
        .any(|stmt| {
            stmt.syntax()
                .ancestors()
                .find(|node| {
                    matches!(
                        node.kind(),
                        JsSyntaxKind::JS_SWITCH_STATEMENT
                            | JsSyntaxKind::JS_FOR_STATEMENT
                            | JsSyntaxKind::JS_FOR_IN_STATEMENT
                            | JsSyntaxKind::JS_FOR_OF_STATEMENT
                            | JsSyntaxKind::JS_WHILE_STATEMENT
                            | JsSyntaxKind::JS_DO_WHILE_STATEMENT
                    )
                })
                .is_some_and(|node| node == *switch_stmt.syntax())
        })
}

fn breaks_early(statement: AnyJsStatement) -> Option<()> {
    let mut stmt_stack = vec![(statement, ScopeMetadata::default())];
    while let Some((stmt, metadata)) = stmt_stack.pop() {
        match stmt {
            AnyJsStatement::JsBlockStatement(block_stmt) => {
                let Some(last) = block_stmt.statements().iter().last() else {
                    // empty statement block
                    return None;
                };
                stmt_stack.push((last, metadata));
            }
            AnyJsStatement::JsBreakStatement(_) => {
                if metadata.is_breakable {
                    // We are inside a breakable structure (switch statement)
                    // that we saw in a previous iteration.
                    return None;
                }
            }
            AnyJsStatement::JsContinueStatement(_)
            | AnyJsStatement::JsReturnStatement(_)
            | AnyJsStatement::JsThrowStatement(_) => {}
            AnyJsStatement::JsIfStatement(if_stmt) => {
                let Some(else_clause) = if_stmt.else_clause() else {
                    // No else clause
                    return None;
                };
                stmt_stack.push((if_stmt.consequent().ok()?, metadata));
                stmt_stack.push((else_clause.alternate().ok()?, metadata));
            }
            AnyJsStatement::JsSwitchStatement(switch_stmt) => {
                // To simplify, We do not take fallthroughs into account.
                // Thus, this can miss some useless else.
                let cases = switch_stmt.cases();
                let Some(last_case) = cases.last() else {
                    // Empty switch
                    return None;
                };
                if last_case.consequent().is_empty() || is_left_by_break(&switch_stmt) {
                    return None;
                }
                // Without a `default` clause, no case may match and control
                // continues after the switch.
                if !cases
                    .iter()
                    .any(|clause| matches!(clause, AnyJsSwitchClause::JsDefaultClause(_)))
                {
                    return None;
                }
                for switch_clause in cases.iter() {
                    if let Some(last) = switch_clause.consequent().last() {
                        stmt_stack.push((last, ScopeMetadata { is_breakable: true }));
                    }
                }
            }
            _ => {
                // labeled statements, loops, try-catch, with statement, and others
                return None;
            }
        }
    }
    Some(())
}
