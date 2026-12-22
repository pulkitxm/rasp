use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClassDeclSyntax, DeclModifierListSyntax, FunctionDeclSyntax, Keyword, SubscriptDeclSyntax,
    Syntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("static_over_final_class", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        check_member(*function, function.modifiers(), report);
    }
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        check_member(*variable, variable.modifiers(), report);
    }
    for subscript in file.nodes::<SubscriptDeclSyntax<'_>>() {
        check_member(*subscript, subscript.modifiers(), report);
    }
}

fn check_member(
    member: Syntax<'_>,
    modifiers: DeclModifierListSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    if !has_modifier(modifiers, Keyword::Class) {
        return;
    }
    if has_modifier(modifiers, Keyword::Final) {
        report.at(
            member.start_position(),
            "Prefer `static` over `final class`",
        );
    } else if is_in_final_class(member) {
        report.at(
            member.start_position(),
            "Prefer `static` over `class` in a final class",
        );
    }
}

fn is_in_final_class(member: Syntax<'_>) -> bool {
    member
        .ancestors()
        .find_map(|ancestor| ancestor.as_::<ClassDeclSyntax<'_>>())
        .is_some_and(|class| has_modifier(class.modifiers(), Keyword::Final))
}

fn has_modifier(modifiers: DeclModifierListSyntax<'_>, keyword: Keyword) -> bool {
    modifiers
        .iter()
        .any(|modifier| modifier.name().is_keyword(keyword))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::{assert_marked, violations};

    const RULE: &str = "static_over_final_class";

    #[test]
    fn only_classes_change_the_context() {
        let inner = "final class A { extension B { ↓class func c() {} } }";
        assert_marked(RULE, "", inner);
        let actor = "final actor A { class func c() {} }";
        assert_marked(RULE, "", actor);
    }

    #[test]
    fn the_finding_starts_at_the_attributes() {
        assert_marked(
            RULE,
            "",
            "final class A {\n  ↓@objc\n  class var b: Int { 1 }\n}",
        );
    }

    #[test]
    fn the_reason_names_the_modifiers_of_the_member() {
        let found = violations(RULE, "", "final class A { class final func b() {} }");
        assert_eq!(found[0].reason, "Prefer `static` over `final class`");
    }
}
