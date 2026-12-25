use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AsExprSyntax, BinaryOperatorExprSyntax, InfixOperatorExprSyntax, NilLiteralExprSyntax,
    OptionalTypeSyntax, Syntax, TokenKind,
};

pub const RULE: Rule = Rule::warning("prefer_type_checking", check);

const REASON: &str = "Prefer `a is X` to `a as? X != nil`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comparison in file.folded_nodes::<InfixOperatorExprSyntax<'_>>() {
        let Some(cast) = cast_compared_with_nil(comparison) else {
            continue;
        };
        let position = cast.as_keyword().start_position();
        report.at(position, REASON);
        let (value, type_) = (*cast.expression(), *cast.type_());
        if comment_count(file, *comparison)
            == comment_count(file, value) + comment_count(file, type_)
        {
            report.edit(
                position,
                comparison.start_position()..comparison.end_position_before_trailing_trivia(),
                format!("{} is {}", file.text(value), file.text(type_)),
            );
        }
    }
}

fn cast_compared_with_nil(comparison: InfixOperatorExprSyntax<'_>) -> Option<AsExprSyntax<'_>> {
    let operator = comparison
        .operator()
        .as_::<BinaryOperatorExprSyntax<'_>>()?;
    if operator.operator().text() != "!=" {
        return None;
    }
    let (left, right) = (comparison.left_operand(), comparison.right_operand());
    let cast = if right.is::<NilLiteralExprSyntax<'_>>() {
        left.as_::<AsExprSyntax<'_>>()?
    } else if left.is::<NilLiteralExprSyntax<'_>>() {
        right.as_::<AsExprSyntax<'_>>()?
    } else {
        return None;
    };
    let is_conditional = cast
        .question_or_exclamation_mark()
        .is_some_and(|mark| mark.token_kind() == TokenKind::PostfixQuestionMark);
    (is_conditional && !cast.type_().is::<OptionalTypeSyntax<'_>>()).then_some(cast)
}

fn comment_count(file: &File<'_>, node: Syntax<'_>) -> usize {
    let end = node.end_position_before_trailing_trivia();
    file.comments_between(node.start_position(), end).len()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "prefer_type_checking";

    #[test]
    fn respects_the_precedence_of_operators() {
        assert_eq!(positions(RULE, "_ = c && a as? B != nil"), [(1, 12)]);
        assert!(positions(RULE, "_ = a ?? b as? C != nil").is_empty());
    }

    #[test]
    fn fixes_both_directions() {
        let source = "_ = f(a as? B != nil, nil != b(/* kept */)\n    as? C) // end\n";
        assert_eq!(
            fixed(RULE, source),
            "_ = f(a is B, b(/* kept */) is C) // end\n"
        );
    }

    #[test]
    fn fix_keeps_comments_between_the_operands() {
        let source = "_ = a as? B /* why */ != nil\n";
        assert_eq!(positions(RULE, source), [(1, 7)]);
        assert_eq!(fixed(RULE, source), source);
    }
}
