use super::Rule;
use crate::lint::calls::starts_uppercase;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureParameterSyntax, ClosureShorthandParameterSyntax, DeclReferenceExprSyntax, ExprSyntax,
    FunctionCallExprSyntax, FunctionParameterSyntax, GenericSpecializationExprSyntax,
    IdentifierPatternSyntax, MemberAccessExprSyntax, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("explicit_init", check).opt_in();

const REASON: &str = "Explicitly calling .init() should be avoided";
const BARE_REASON: &str = "Prefer named constructors over .init and type inference";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let includes_bare = options.bool("include_bare_init", false);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(access) = call
            .called_expression()
            .as_::<MemberAccessExprSyntax<'_>>()
            .filter(|access| access.decl_name().base_name().text() == "init")
        else {
            continue;
        };
        match access.base() {
            Some(base) if is_type_name(file, base) => {
                let position = base.end_position_before_trailing_trivia();
                report.at(position, REASON);
                let removed = access.period().position()..access.end_position();
                let keeps_comments =
                    file.comments_between(position, removed.end)
                        .iter()
                        .all(|comment| {
                            comment.end() <= removed.start && comment.text.starts_with("/*")
                        });
                if keeps_comments && !is_variable(file, base) {
                    report.edit(position, removed, "");
                }
            }
            None if includes_bare => report.at(access.period().start_position(), BARE_REASON),
            _ => {}
        }
    }
}

fn is_variable(file: &File<'_>, base: ExprSyntax<'_>) -> bool {
    let Some(name) = base.as_::<DeclReferenceExprSyntax<'_>>() else {
        return false;
    };
    let name = name.base_name().text();
    let is_name = |token: TokenSyntax<'_>| token.text() == name;
    file.nodes::<IdentifierPatternSyntax<'_>>()
        .any(|pattern| is_name(pattern.identifier()))
        || file
            .nodes::<ClosureShorthandParameterSyntax<'_>>()
            .any(|parameter| is_name(parameter.name()))
        || file
            .nodes::<ClosureParameterSyntax<'_>>()
            .any(|parameter| is_name(parameter.second_name().unwrap_or(parameter.first_name())))
        || file
            .nodes::<FunctionParameterSyntax<'_>>()
            .any(|parameter| is_name(parameter.second_name().unwrap_or(parameter.first_name())))
}

fn is_type_name(file: &File<'_>, expression: ExprSyntax<'_>) -> bool {
    if let Some(name) = expression.as_::<DeclReferenceExprSyntax<'_>>() {
        return starts_uppercase(name.base_name().text());
    }
    if expression.is::<MemberAccessExprSyntax<'_>>() {
        let name = file.text(*expression);
        return name
            .strip_prefix('.')
            .unwrap_or(name)
            .split('.')
            .all(starts_uppercase);
    }
    expression
        .as_::<GenericSpecializationExprSyntax<'_>>()
        .and_then(|generic| generic.expression().as_::<DeclReferenceExprSyntax<'_>>())
        .is_some_and(|name| starts_uppercase(name.base_name().text()))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn reports_implicit_members_and_generic_types() {
        assert_marked(
            "explicit_init",
            "",
            "_ = .Kind↓.init()\n_ = Box<Int>↓.init()\n_ = .kind.init()",
        );
    }

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed("explicit_init", "_ = Foo.init /* why */ (1)"),
            "_ = Foo.init /* why */ (1)"
        );
        assert_eq!(
            fixed("explicit_init", "_ = Foo // why\n  .init(1)"),
            "_ = Foo // why\n  .init(1)"
        );
    }

    #[test]
    fn a_variable_that_holds_a_type_keeps_the_call() {
        for source in [
            "[A.self].map { Type in Type.init(1) }",
            "func f(Type: A.Type) { Type.init(1) }",
            "let Type = A.self; Type.init(1)",
        ] {
            assert_eq!(fixed("explicit_init", source), source);
        }
    }
}
