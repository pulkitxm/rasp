use super::Rule;
use crate::lint::attributes::{attribute_name, attributes, has_attribute};
use crate::lint::escapes::escapes;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclListSyntax, AttributeSyntax, AttributedTypeSyntax, FunctionDeclSyntax,
    FunctionParameterClauseSyntax, InitializerDeclSyntax, OptionalTypeSyntax, SubscriptDeclSyntax,
    Syntax, SyntaxCollection, TupleTypeSyntax, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("unneeded_escaping", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    if !file.source.contains("escaping") {
        return;
    }
    let mut check_parameters = |parameters, bodies: &[Syntax<'_>]| {
        check_parameters(parameters, bodies, report);
    };
    for function in file.folded_nodes::<FunctionDeclSyntax<'_>>() {
        if let Some(body) = function.body() {
            let parameters = function.signature().parameter_clause();
            check_parameters(parameters, &[*body]);
        }
    }
    for initializer in file.folded_nodes::<InitializerDeclSyntax<'_>>() {
        if let Some(body) = initializer.body() {
            let parameters = initializer.signature().parameter_clause();
            check_parameters(parameters, &[*body]);
        }
    }
    for subscript in file.folded_nodes::<SubscriptDeclSyntax<'_>>() {
        let bodies = getter_and_other_bodies(subscript);
        check_parameters(subscript.parameter_clause(), &bodies);
    }
}

fn getter_and_other_bodies(subscript: SubscriptDeclSyntax<'_>) -> Vec<Syntax<'_>> {
    let Some(block) = subscript.accessor_block() else {
        return Vec::new();
    };
    let Some(accessors) = block.accessors().as_::<AccessorDeclListSyntax<'_>>() else {
        return vec![block.accessors()];
    };
    let has_getter = accessors
        .iter()
        .any(|accessor| accessor.accessor_specifier().text() == "get" && accessor.body().is_some());
    accessors
        .iter()
        .filter(|_| has_getter)
        .filter_map(|accessor| Some(*accessor.body()?))
        .collect()
}

fn check_parameters(
    parameters: FunctionParameterClauseSyntax<'_>,
    bodies: &[Syntax<'_>],
    report: &mut Report<'_, '_>,
) {
    if bodies.is_empty() {
        return;
    }
    for parameter in parameters.parameters().iter() {
        let Some(attribute) = escaping_attribute(parameter.type_()) else {
            continue;
        };
        let name = parameter
            .second_name()
            .unwrap_or(parameter.first_name())
            .text();
        let is_autoclosure = attribute
            .parent()
            .and_then(Syntax::as_)
            .is_some_and(|list| has_attribute(list, "autoclosure"));
        if bodies
            .iter()
            .any(|body| escapes(name, is_autoclosure, *body))
        {
            continue;
        }
        report.at(
            attribute.start_position(),
            format!("@escaping attribute not required as '{name}' does not escape"),
        );
    }
}

fn escaping_attribute(type_: TypeSyntax<'_>) -> Option<AttributeSyntax<'_>> {
    let attributed = match type_.as_::<OptionalTypeSyntax<'_>>() {
        Some(optional) => optional
            .wrapped_type()
            .as_::<TupleTypeSyntax<'_>>()?
            .elements()
            .only()?
            .type_(),
        None => type_,
    };
    let attributed = attributed.as_::<AttributedTypeSyntax<'_>>()?;
    attributes(attributed.attributes())
        .find(|attribute| attribute_name(*attribute) == Some("escaping"))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn checks_every_accessor() {
        assert_marked(
            "unneeded_escaping",
            "",
            "subscript(c: @escaping () -> Void) -> Int { get { c(); return 1 } set { d = c } }",
        );
    }

    #[test]
    fn passes_the_value_of_an_autoclosure_on() {
        assert_marked(
            "unneeded_escaping",
            "",
            "func f(c: @escaping @autoclosure () -> Int) { g(c()) }\nfunc f(c: ↓@escaping @autoclosure () -> Int) { c() }",
        );
    }

    #[test]
    fn a_member_keeps_the_closure() {
        let method = "class A { func f(c: @escaping () -> Void) { let d = e; d.g = c } }";
        assert_marked("unneeded_escaping", "", method);
        let function = "func f(d: D, c: @escaping () -> Void) { d.g = c }";
        assert_marked("unneeded_escaping", "", &function.replace('@', "\u{2193}@"));
    }

    #[test]
    fn keeps_the_attribute_because_only_types_show_how_a_closure_is_used() {
        for source in [
            "func run(f: @escaping () -> Void) { func go() { f() }; later { go() } }",
            "func f(c: @escaping () -> Void) { c() }",
            "final class A { func m(c: @escaping () -> Void) { c() } }",
        ] {
            assert_eq!(fixed("unneeded_escaping", source), source);
        }
    }
}
