use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DiscardAssignmentExprSyntax, ExprSyntax, ExpressionPatternSyntax,
    OptionalBindingConditionSyntax, PatternSyntax, SyntaxCollection, TokenKind, TryExprSyntax,
    TupleExprSyntax,
};

pub const RULE: Rule = Rule::warning("unused_optional_binding", check);

const REASON: &str = "Prefer `!= nil` over `let _ =`";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignores_optional_try = options.bool("ignore_optional_try", false);
    for binding in file.nodes::<OptionalBindingConditionSyntax<'_>>() {
        let pattern = binding.pattern();
        if binds_nothing(pattern) && !(ignores_optional_try && is_optional_try(binding)) {
            report.at(pattern.start_position(), REASON);
        }
    }
}

fn binds_nothing(pattern: PatternSyntax<'_>) -> bool {
    pattern
        .as_::<ExpressionPatternSyntax<'_>>()
        .is_some_and(|pattern| discards_everything(pattern.expression()))
}

fn discards_everything(expression: ExprSyntax<'_>) -> bool {
    expression.is::<DiscardAssignmentExprSyntax<'_>>()
        || expression
            .as_::<TupleExprSyntax<'_>>()
            .is_some_and(|tuple| {
                tuple
                    .elements()
                    .iter()
                    .all(|element| discards_everything(element.expression()))
            })
}

fn is_optional_try(binding: OptionalBindingConditionSyntax<'_>) -> bool {
    binding
        .initializer()
        .and_then(|initializer| initializer.value().as_::<TryExprSyntax<'_>>())
        .and_then(TryExprSyntax::question_or_exclamation_mark)
        .is_some_and(|mark| mark.token_kind() == TokenKind::PostfixQuestionMark)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "unused_optional_binding";

    #[test]
    fn tuples_are_searched_to_the_bottom() {
        assert_marked(RULE, "", "if let ↓((_, _), _) = a {}");
        assert_marked(RULE, "", "if let ((_, b), _) = a {}");
    }

    #[test]
    fn only_a_plain_optional_try_can_be_ignored() {
        let options = "{ignore_optional_try: true}";
        assert_marked(RULE, "", "if let ↓_ = try? a {}");
        assert_marked(RULE, options, "if let _ = try? a {}");
        assert_marked(RULE, options, "if let ↓_ = try? a ?? b {}");
        assert_marked(RULE, options, "if let ↓_ = try! a {}");
    }
}
