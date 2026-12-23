use rustc_hash::FxHashSet;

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
    let mut variables = None;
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
                let variables = variables.get_or_insert_with(|| variables_of(file));
                if keeps_comments && !variables.contains(file.text(*base)) {
                    report.edit(position, removed, "");
                }
            }
            None if includes_bare => report.at(access.period().start_position(), BARE_REASON),
            _ => {}
        }
    }
}

fn variables_of<'a>(file: &File<'a>) -> FxHashSet<&'a str> {
    let patterns = file.nodes::<IdentifierPatternSyntax<'_>>();
    let shorthands = file.nodes::<ClosureShorthandParameterSyntax<'_>>();
    let closures = file.nodes::<ClosureParameterSyntax<'_>>();
    let functions = file.nodes::<FunctionParameterSyntax<'_>>();
    patterns
        .map(IdentifierPatternSyntax::identifier)
        .chain(shorthands.map(ClosureShorthandParameterSyntax::name))
        .chain(closures.map(|node| node.second_name().unwrap_or(node.first_name())))
        .chain(functions.map(|node| node.second_name().unwrap_or(node.first_name())))
        .map(TokenSyntax::text)
        .collect()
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
