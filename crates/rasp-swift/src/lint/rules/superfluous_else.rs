use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::trivia::length_through;
use crate::syntax::{
    AvailabilityConditionSyntax, CodeBlockItemListSyntax, CodeBlockItemSyntax, CodeBlockSyntax,
    DeclSyntax, ExpressionStmtSyntax, IfExprSyntax, Syntax, SyntaxCollection, SyntaxKind,
    TokenKind, TokenSyntax, TriviaPiece,
};

pub const RULE: Rule = Rule::warning("superfluous_else", check).opt_in();

const REASON: &str =
    "Else branches should be avoided when the previous if-block exits the current scope";
const INDENTATION: usize = 4;

struct Branch<'a> {
    first_if: IfExprSyntax<'a>,
    before: CodeBlockSyntax<'a>,
    keyword: TokenSyntax<'a>,
    body: Syntax<'a>,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut unwrapped_end = 0;
    for first_if in file.nodes::<IfExprSyntax<'_>>() {
        if first_if
            .parent()
            .is_some_and(|parent| parent.is::<IfExprSyntax<'_>>())
        {
            continue;
        }
        let is_fixable = is_statement(first_if)
            && !is_alone_in_its_block(first_if)
            && first_if.start_position() >= unwrapped_end;
        for branch in superfluous(first_if) {
            report.at(branch.keyword.start_position(), REASON);
            if !is_fixable {
                continue;
            }
            match branch.body.as_::<CodeBlockSyntax<'_>>() {
                Some(body) => {
                    if !declares_names(body) && unwrap_block(file, &branch, body, report) {
                        unwrapped_end = body.right_brace().end_position();
                    }
                }
                None => separate(file, &branch, report),
            }
        }
    }
}

fn is_statement(expression: IfExprSyntax<'_>) -> bool {
    expression.parent().is_some_and(|statement| {
        statement.is::<ExpressionStmtSyntax<'_>>()
            && statement
                .parent()
                .is_some_and(|item| item.is::<CodeBlockItemSyntax<'_>>())
    })
}

fn is_alone_in_its_block(expression: IfExprSyntax<'_>) -> bool {
    expression
        .ancestors()
        .find_map(|ancestor| ancestor.as_::<CodeBlockItemListSyntax<'_>>())
        .is_some_and(|list| list.len() == 1)
}

fn declares_names(body: CodeBlockSyntax<'_>) -> bool {
    body.statements().iter().any(|statement| {
        let item = statement.item();
        item.is::<DeclSyntax<'_>>()
            || matches!(item.kind(), SyntaxKind::DeferStmt | SyntaxKind::GuardStmt)
    })
}

fn superfluous(first_if: IfExprSyntax<'_>) -> Vec<Branch<'_>> {
    let mut branches = Vec::new();
    let mut next = Some(first_if);
    while let Some(current) = next {
        let Some((keyword, body)) = current.else_keyword().zip(current.else_body()) else {
            break;
        };
        if checks_availability(current) || !exits(current.body()) {
            break;
        }
        branches.push(Branch {
            first_if,
            before: current.body(),
            keyword,
            body,
        });
        next = body.as_();
    }
    branches
}

fn checks_availability(statement: IfExprSyntax<'_>) -> bool {
    statement
        .conditions()
        .only()
        .and_then(|element| element.condition().as_::<AvailabilityConditionSyntax<'_>>())
        .is_some_and(|condition| {
            condition.availability_keyword().token_kind() == TokenKind::PoundAvailable
        })
}

fn exits(body: CodeBlockSyntax<'_>) -> bool {
    let Some(item) = body.statements().last().map(CodeBlockItemSyntax::item) else {
        return false;
    };
    match item.kind() {
        SyntaxKind::BreakStmt
        | SyntaxKind::ContinueStmt
        | SyntaxKind::ReturnStmt
        | SyntaxKind::ThrowStmt => true,
        SyntaxKind::ExpressionStmt => item
            .as_::<ExpressionStmtSyntax<'_>>()
            .and_then(|statement| statement.expression().as_())
            .is_some_and(all_branches_exit),
        _ => false,
    }
}

fn all_branches_exit(statement: IfExprSyntax<'_>) -> bool {
    let mut current = statement;
    while exits(current.body()) {
        let Some(body) = current.else_body() else {
            return false;
        };
        match body.as_() {
            Some(next) => current = next,
            None => return body.as_().is_some_and(exits),
        }
    }
    false
}

fn separate(file: &File<'_>, branch: &Branch<'_>, report: &mut Report<'_, '_>) {
    let start = branch.before.end_position_before_trailing_trivia();
    let end = branch.body.start_position();
    if !file.comments_between(start, end).is_empty() {
        return;
    }
    let first = branch.first_if.start_position();
    let indentation = file.indentation(first);
    report.edit(
        branch.keyword.start_position(),
        start..end,
        format!("\n{indentation}"),
    );
}

fn unwrap_block(
    file: &File<'_>,
    branch: &Branch<'_>,
    body: CodeBlockSyntax<'_>,
    report: &mut Report<'_, '_>,
) -> bool {
    let violation = branch.keyword.start_position();
    let start = branch.before.end_position_before_trailing_trivia();
    let (left, right) = (body.left_brace(), body.right_brace());
    let has_comments = |start, end| !file.comments_between(start, end).is_empty();
    let is_followed_by_newline = right
        .next_token()
        .is_none_or(|next| next.token_kind() == TokenKind::EndOfFile || starts_with_newline(next));
    if has_comments(start, left.end_position())
        || has_comments(right.start_position(), right.end_position())
        || !is_followed_by_newline
    {
        return false;
    }
    let end = right.end_position_before_trailing_trivia();
    let Some((first, last)) = body
        .statements()
        .first_token()
        .zip(body.statements().last_token())
    else {
        if !has_comments(start, end) {
            report.edit(violation, start..end, "");
        }
        return false;
    };
    if !starts_with_newline(first) || has_comments(last.start_position(), last.end_position()) {
        return false;
    }
    report.edit(violation, start..left.end_position(), "");
    remove_indentation(file, violation, first.position()..right.position(), report);
    let trivia = right.leading_trivia();
    let kept = trivia
        .iter()
        .rposition(|piece| piece.is_comment())
        .map_or(0, |index| length_through(trivia, index));
    if kept > 0 {
        remove_indentation(
            file,
            violation,
            right.position()..right.position() + 1,
            report,
        );
    }
    for range in [
        last.end_position_before_trailing_trivia()..last.end_position(),
        right.position() + kept..end,
        end..right.end_position(),
    ] {
        report.edit(violation, range, "");
    }
    true
}

fn starts_with_newline(token: TokenSyntax<'_>) -> bool {
    let trivia = token.leading_trivia();
    trivia.first().is_some_and(|piece| piece.is_newline())
}

fn remove_indentation(
    file: &File<'_>,
    violation: usize,
    range: std::ops::Range<usize>,
    report: &mut Report<'_, '_>,
) {
    let first = file
        .tokens
        .partition_point(|token| token.position() < range.start);
    for token in file.tokens.iter().skip(first) {
        if token.position() >= range.end {
            break;
        }
        let trivia = token.leading_trivia();
        let mut position = token.position();
        for [piece, next] in trivia.array_windows() {
            position += piece.byte_len();
            let TriviaPiece::Spaces(spaces) = *next else {
                continue;
            };
            if piece.is_newline() && spaces >= INDENTATION {
                report.edit(violation, position..position + INDENTATION, "");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "superfluous_else";

    fn in_function(lines: &str) -> String {
        format!("func a() {{\n{lines}}}\n")
    }

    #[test]
    fn a_nested_if_leaves_only_with_all_its_branches() {
        let source = in_function(
            "    if b {\n        if c { return } else if d { return }\n    } else {\n        e()\n    }\n",
        );
        assert_eq!(positions(RULE, &source), [(3, 25)]);
        let source = in_function(
            "    if b {\n        if c { return } else { throw d }\n    } else {\n        e()\n    }\n",
        );
        assert_eq!(positions(RULE, &source), [(3, 25), (4, 7)]);
    }

    #[test]
    fn a_chain_becomes_statements_of_their_own() {
        let source = in_function(
            "    if b {\n        return\n    } else if c {\n        return\n    } else {\n        \
             if d {\n            return\n        } else if e {\n            f()\n        }\n    }\n    g()\n",
        );
        assert_eq!(
            fixed(RULE, &source),
            in_function(
                "    if b {\n        return\n    }\n    if c {\n        return\n    }\n    if d {\n        \
                 return\n    }\n    if e {\n        f()\n    }\n    g()\n",
            )
        );
    }

    #[test]
    fn nothing_is_changed_when_code_or_a_comment_would_be_lost() {
        for lines in [
            "    if b { return } else { c() }\n",
            "    if b {\n        return\n    } else { // c\n        c()\n    }\n",
            "    if b {\n        return\n    } else {\n        c() // c\n    }\n",
            "    if b {\n        return\n    } else {\n        c()\n    }; d()\n",
            "    let c = if b {\n        throw d\n    } else {\n        e\n    }\n",
        ] {
            let source = in_function(lines);
            assert_eq!(positions(RULE, &source).len(), 1, "{source}");
            assert_eq!(fixed(RULE, &source), source);
        }
    }

    #[test]
    fn keeps_an_else_whose_names_or_value_would_change() {
        for source in [
            "func f() {\n    if b {\n        return\n    } else {\n        defer { u() }\n    }\n    g()\n}\n",
            "func f() {\n    if b {\n        return\n    } else {\n        let a = 1\n    }\n    g()\n}\n",
            "func f() {\n    if b {\n        return\n    } else {\n        guard c else { return }\n    }\n    g()\n}\n",
            "func f() -> Int {\n    if b {\n        throw e\n    } else {\n        1\n    }\n}\n",
        ] {
            assert_eq!(fixed(RULE, source), source);
        }
    }
}
