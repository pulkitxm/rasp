use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    IdentifierTypeSyntax, ReturnClauseSyntax, SyntaxCollection, TupleTypeSyntax, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("void_return", check);

const REASON: &str = "Prefer `-> Void` over `-> ()`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for clause in file.nodes::<ReturnClauseSyntax<'_>>() {
        let type_ = clause.type_();
        if !is_void_tuple(type_) {
            continue;
        }
        let start = type_.start_position();
        let end = type_.end_position_before_trailing_trivia();
        report.at(start, REASON);
        if file.comments_between(start, end).is_empty() {
            report.edit(start, start..end, "Void");
        }
    }
}

fn is_void_tuple(type_: TypeSyntax<'_>) -> bool {
    let Some(tuple) = type_.as_::<TupleTypeSyntax<'_>>() else {
        return false;
    };
    let elements = tuple.elements();
    elements.is_empty()
        || elements
            .only()
            .and_then(|element| element.type_().as_::<IdentifierTypeSyntax<'_>>())
            .is_some_and(|name| name.name().text() == "Void")
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "void_return";

    #[test]
    fn keeps_comments_inside_the_parentheses() {
        let source = "func f() -> (/* a */) {}";
        assert_eq!(positions(RULE, "", source), [(1, Some(13))]);
        assert_eq!(fixed(RULE, "", source), source);
    }

    #[test]
    fn repairs_nested_function_types() {
        assert_eq!(
            fixed(RULE, "", "let f: (() -> ()) -> ( Void )"),
            "let f: (() -> Void) -> Void"
        );
    }
}
