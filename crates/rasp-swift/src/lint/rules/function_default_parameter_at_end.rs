use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributedTypeSyntax, FunctionDeclSyntax, FunctionParameterSyntax, FunctionSignatureSyntax,
    FunctionTypeSyntax, InitializerDeclSyntax, Keyword, MacroExpansionExprSyntax,
    OptionalTypeSyntax, SyntaxCollection, TupleTypeSyntax, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("function_default_parameter_at_end", check).opt_in();

const REASON: &str =
    "Prefer to locate parameters with defaults toward the end of the parameter list";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignores_isolation = options.bool("ignore_first_isolation_inheritance_parameter", true);
    let functions = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .map(|function| (function.modifiers(), function.signature()));
    let initializers = file
        .nodes::<InitializerDeclSyntax<'_>>()
        .map(|initializer| (initializer.modifiers(), initializer.signature()));
    for (modifiers, signature) in functions.chain(initializers) {
        if !has_modifier(modifiers, Keyword::Override) {
            check_signature(signature, ignores_isolation, report);
        }
    }
}

fn check_signature(
    signature: FunctionSignatureSyntax<'_>,
    ignores_isolation: bool,
    report: &mut Report<'_, '_>,
) {
    let parameters: Vec<_> = signature
        .parameter_clause()
        .parameters()
        .iter()
        .enumerate()
        .filter(|(index, parameter)| {
            !(ignores_isolation && *index == 0 && inherits_isolation(*parameter))
        })
        .map(|(_, parameter)| parameter)
        .filter(|parameter| !takes_closure(*parameter))
        .collect();
    for [parameter, next] in parameters.array_windows() {
        if parameter.default_value().is_some() && next.default_value().is_none() {
            report.at(parameter.start_position(), REASON);
        }
    }
}

fn inherits_isolation(parameter: FunctionParameterSyntax<'_>) -> bool {
    parameter
        .default_value()
        .and_then(|default| default.value().as_::<MacroExpansionExprSyntax<'_>>())
        .is_some_and(|expansion| expansion.macro_name().text() == "isolation")
}

fn takes_closure(parameter: FunctionParameterSyntax<'_>) -> bool {
    let is_escaping = parameter
        .type_()
        .as_::<AttributedTypeSyntax<'_>>()
        .is_some_and(|attributed| has_attribute(attributed.attributes(), "escaping"));
    is_escaping || is_closure(parameter.type_())
}

fn is_closure(type_: TypeSyntax<'_>) -> bool {
    if let Some(attributed) = type_.as_::<AttributedTypeSyntax<'_>>() {
        return is_closure(attributed.base_type());
    }
    if let Some(optional) = type_.as_::<OptionalTypeSyntax<'_>>() {
        return is_closure(optional.wrapped_type());
    }
    if let Some(tuple) = type_.as_::<TupleTypeSyntax<'_>>() {
        return tuple
            .elements()
            .only()
            .is_some_and(|element| is_closure(element.type_()));
    }
    type_.is::<FunctionTypeSyntax<'_>>()
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "function_default_parameter_at_end";

    #[test]
    fn closures_are_transparent() {
        let source = "func a(b: Int = 0, c: () -> Void = {}, d: Int) {}\n";
        assert_eq!(positions(RULE, source), [(1, 8)]);
        assert!(positions(RULE, "func a(b: Int = 0, c: @escaping D) {}\n").is_empty());
        assert_eq!(
            positions(RULE, "func a(b: Int = 0, c: @Sendable D) {}\n"),
            [(1, 8)]
        );
    }

    #[test]
    fn only_the_last_default_before_a_parameter_is_reported() {
        let source = "func a(b: Int = 0, c: Int = 0, d: Int) {}\n";
        assert_eq!(positions(RULE, source), [(1, 20)]);
    }
}
