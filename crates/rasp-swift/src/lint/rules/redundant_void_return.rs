use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureSignatureSyntax, FunctionDeclSyntax, FunctionSignatureSyntax, FunctionTypeSyntax,
    IdentifierTypeSyntax, ReturnClauseSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection,
    TokenSyntax, TupleTypeSyntax, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("redundant_void_return", check);

const REASON: &str = "Returning Void in a function declaration is redundant";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let includes_closures = options.bool("include_closures", true);
    for clause in file.nodes::<ReturnClauseSyntax<'_>>() {
        let Some(parent) = clause.parent() else {
            continue;
        };
        if parent.is::<FunctionTypeSyntax<'_>>()
            || parent.is::<SubscriptDeclSyntax<'_>>()
            || !includes_closures && parent.is::<ClosureSignatureSyntax<'_>>()
            || !is_void(clause.type_())
        {
            continue;
        }
        let Some(previous) = clause.previous_token() else {
            continue;
        };
        let position = previous.end_position_before_trailing_trivia();
        report.at(position, REASON);
        if is_of_function(parent)
            && let Some((range, text)) = removal(file, previous, clause)
        {
            report.edit(position, range, text);
        }
    }
}

fn is_of_function(signature: Syntax<'_>) -> bool {
    signature.is::<FunctionSignatureSyntax<'_>>()
        && signature
            .parent()
            .is_some_and(|parent| parent.is::<FunctionDeclSyntax<'_>>())
}

fn removal<'a>(
    file: &File<'a>,
    previous: TokenSyntax<'a>,
    clause: ReturnClauseSyntax<'a>,
) -> Option<(std::ops::Range<usize>, &'static str)> {
    let has_comments = |start, end| !file.comments_between(start, end).is_empty();
    let previous_end = previous.end_position_before_trailing_trivia();
    let arrow = clause.start_position();
    let type_end = clause.end_position_before_trailing_trivia();
    let end = clause.end_position();
    if has_comments(arrow, type_end) {
        return None;
    }
    let ends_line = clause
        .next_token()
        .is_none_or(|next| !next.leading_trivia().is_empty());
    if has_comments(previous_end, arrow) || !ends_line && previous_end < arrow {
        let end = if has_comments(type_end, end) {
            type_end
        } else {
            end
        };
        return Some((arrow..end, ""));
    }
    let is_glued = previous_end == arrow && type_end == end && !ends_line;
    Some((previous_end..type_end, if is_glued { " " } else { "" }))
}

fn is_void(type_: TypeSyntax<'_>) -> bool {
    if let Some(name) = type_.as_::<IdentifierTypeSyntax<'_>>() {
        return name.name().text() == "Void";
    }
    type_
        .as_::<TupleTypeSyntax<'_>>()
        .is_some_and(|tuple| tuple.elements().is_empty())
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "redundant_void_return";

    #[test]
    fn keeps_comments_and_separates_words() {
        for (source, expected) in [
            ("func f() -> /* a */ Void {}", "func f() -> /* a */ Void {}"),
            ("func f() -> Void /* a */ {}", "func f()  /* a */ {}"),
            ("func f() // a\n  -> Void {}", "func f() // a\n  {}"),
            ("f { a->Void in }", "f { a->Void in }"),
            ("f { a ->()in }", "f { a ->()in }"),
            ("func f() -> Void\n{}", "func f()\n{}"),
        ] {
            assert_eq!(fixed(RULE, "", source), expected);
        }
    }

    #[test]
    fn leaves_the_required_type_of_a_subscript() {
        let source = "struct A { subscript() -> Void { () } }";
        assert!(positions(RULE, "", source).is_empty());
    }

    #[test]
    fn can_leave_closures() {
        let options = "redundant_void_return: {include_closures: false}";
        assert!(positions(RULE, options, "f { a -> Void in }").is_empty());
    }

    #[test]
    fn keeps_the_return_type_of_a_closure() {
        let source = "run { () -> Void in compute() }";
        assert_eq!(
            crate::lint::testing::fixed("redundant_void_return", source),
            source
        );
        assert_eq!(
            crate::lint::testing::fixed("redundant_void_return", "func f() -> Void {}"),
            "func f() {}"
        );
    }
}
