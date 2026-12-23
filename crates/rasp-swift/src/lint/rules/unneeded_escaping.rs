use rustc_hash::FxHashSet;

use super::Rule;
use crate::lint::attributes::{attribute_name, attributes, has_attribute, has_modifier};
use crate::lint::escapes::{Escape, escape_of};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclListSyntax, AttributeSyntax, AttributedTypeSyntax, ClassDeclSyntax,
    DeclModifierListSyntax, FunctionDeclSyntax, FunctionParameterClauseSyntax,
    InitializerDeclSyntax, Keyword, OptionalTypeSyntax, SubscriptDeclSyntax, Syntax,
    SyntaxCollection, SyntaxKind, TupleTypeSyntax, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("unneeded_escaping", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    if !file.source.contains("escaping") {
        return;
    }
    let overridden: FxHashSet<_> = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .filter(|function| has_modifier(function.modifiers(), Keyword::Override))
        .map(|function| plain_name(function))
        .collect();
    let mut check_parameters = |owner, parameters, bodies: &[Syntax<'_>]| {
        check_parameters(file, &overridden, owner, parameters, bodies, report);
    };
    for function in file.folded_nodes::<FunctionDeclSyntax<'_>>() {
        if let Some(body) = function.body() {
            let parameters = function.signature().parameter_clause();
            check_parameters(*function, parameters, &[*body]);
        }
    }
    for initializer in file.folded_nodes::<InitializerDeclSyntax<'_>>() {
        if let Some(body) = initializer.body() {
            let parameters = initializer.signature().parameter_clause();
            check_parameters(*initializer, parameters, &[*body]);
        }
    }
    for subscript in file.folded_nodes::<SubscriptDeclSyntax<'_>>() {
        let bodies = getter_and_other_bodies(subscript);
        check_parameters(*subscript, subscript.parameter_clause(), &bodies);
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
    file: &File<'_>,
    overridden: &FxHashSet<&str>,
    owner: Syntax<'_>,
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
        let escapes: Vec<_> = bodies
            .iter()
            .map(|body| escape_of(name, is_autoclosure, *body))
            .collect();
        if escapes.contains(&Escape::Certain) {
            continue;
        }
        let start = attribute.start_position();
        report.at(
            start,
            format!("@escaping attribute not required as '{name}' does not escape"),
        );
        if !escapes.contains(&Escape::Possible) && !may_be_overridden(overridden, owner) {
            let end = attribute.end_position_before_trailing_trivia();
            let blanks = usize::from(file.source[end..].starts_with(' '));
            report.edit(start, start..end + blanks, "");
        }
    }
}

fn plain_name(function: FunctionDeclSyntax<'_>) -> &str {
    function.name().text().trim_matches('`')
}

fn may_be_overridden(overridden: &FxHashSet<&str>, member: Syntax<'_>) -> bool {
    let has = |member: Syntax<'_>, keyword| {
        member
            .children()
            .find_map(|child| child.as_::<DeclModifierListSyntax<'_>>())
            .is_some_and(|list| has_modifier(list, keyword))
    };
    if has(member, Keyword::Override) {
        return true;
    }
    if has(member, Keyword::Final) || has(member, Keyword::Static) {
        return false;
    }
    let is_in_open_class = member.ancestors().find_map(|owner| match owner.kind() {
        SyntaxKind::ClassDecl => {
            let class = owner.as_::<ClassDeclSyntax<'_>>()?;
            Some(!has_modifier(class.modifiers(), Keyword::Final))
        }
        SyntaxKind::AccessorBlock
        | SyntaxKind::ActorDecl
        | SyntaxKind::ClosureExpr
        | SyntaxKind::CodeBlock
        | SyntaxKind::EnumDecl
        | SyntaxKind::ExtensionDecl
        | SyntaxKind::StructDecl => Some(false),
        _ => None,
    });
    let is_local_to_file = has(member, Keyword::Private) || has(member, Keyword::Fileprivate);
    is_in_open_class.unwrap_or_default()
        && (!is_local_to_file
            || member
                .as_::<FunctionDeclSyntax<'_>>()
                .is_none_or(|function| overridden.contains(plain_name(function))))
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
    fn keeps_the_attribute_when_the_value_may_be_used_later() {
        assert_eq!(
            fixed(
                "unneeded_escaping",
                "func f(c: @escaping () -> Void) { g(c as Any) }"
            ),
            "func f(c: @escaping () -> Void) { g(c as Any) }"
        );
    }

    #[test]
    fn a_member_keeps_the_closure() {
        let method = "class A { func f(c: @escaping () -> Void) { let d = e; d.g = c } }";
        assert_marked("unneeded_escaping", "", method);
        let function = "func f(d: D, c: @escaping () -> Void) { d.g = c }";
        assert_marked("unneeded_escaping", "", &function.replace('@', "↓@"));
        assert_eq!(fixed("unneeded_escaping", function), function);
    }

    #[test]
    fn keeps_the_attribute_when_a_variable_with_a_type_gets_the_closure() {
        for source in [
            "func f(c: @escaping () -> Void) { let d: () -> Void = c; d() }",
            "func f(c: @escaping () -> Void) { let d: () -> Void; d = c; d() }",
        ] {
            assert_eq!(fixed("unneeded_escaping", source), source);
        }
        assert_eq!(
            fixed(
                "unneeded_escaping",
                "func f(c: @escaping () -> Void) { let d = c; d() }"
            ),
            "func f(c: () -> Void) { let d = c; d() }"
        );
    }

    #[test]
    fn keeps_the_attribute_of_a_method_that_belongs_to_a_family() {
        let method = "func m(c: @escaping () -> Void) { c() }";
        for source in [
            format!("class A: B {{ override {method} }}"),
            format!("final class A: B {{ override {method} }}"),
            format!("class A {{ {method} }}"),
            format!("class A {{ private {method} }}; class B: A {{ override func `m`() {{ }} }}"),
            format!("class A {{\n#if DEBUG\n{method}\n#endif\n}}"),
        ] {
            assert_eq!(fixed("unneeded_escaping", &source), source);
        }
        for source in [
            format!("final class A {{ {method} }}"),
            format!("class A {{ private {method} }}"),
            format!("struct A {{ {method} }}"),
            format!("class A {{ var a: Int {{ {method}; return 1 }} }}"),
            format!("class A {{ let a = {{ {method} }} }}"),
        ] {
            let expected = source.replace("@escaping ", "");
            assert_eq!(fixed("unneeded_escaping", &source), expected);
        }
    }

    #[test]
    fn follows_a_name_with_or_without_backticks() {
        for source in [
            "func f(`c`: @escaping () -> Void) { d = c }",
            "func f(c: @escaping () -> Void) { d = `c` }",
        ] {
            assert_eq!(fixed("unneeded_escaping", source), source);
        }
    }
}
