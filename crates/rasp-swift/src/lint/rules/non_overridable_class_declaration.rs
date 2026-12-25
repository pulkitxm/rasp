use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::declarations::is_in_protocol;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClassDeclSyntax, FunctionDeclSyntax, Keyword, Syntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("non_overridable_class_declaration", check).opt_in();

const FINAL_CLASS: &str = "final class";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let replacement = options
        .choice("final_class_modifier", &[FINAL_CLASS, "static"])
        .unwrap_or(FINAL_CLASS);
    let methods = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .map(|function| (*function, function.modifiers(), "methods"));
    let properties = file
        .nodes::<VariableDeclSyntax<'_>>()
        .map(|variable| (*variable, variable.modifiers(), "properties"));
    for (node, modifiers, kind) in methods.chain(properties) {
        let Some(modifier) = modifiers
            .iter()
            .find(|modifier| modifier.name().is_keyword(Keyword::Class))
        else {
            continue;
        };
        if has_modifier(modifiers, Keyword::Final) || is_in_protocol(node) {
            continue;
        }
        let is_in_final_class = is_in_final_class(node);
        let reason = if is_in_final_class {
            format!("Class {kind} in final classes should themselves be final")
        } else if has_modifier(modifiers, Keyword::Private) {
            "Private class methods and properties should be declared final".to_owned()
        } else {
            continue;
        };
        let start = modifier.start_position();
        let end = modifier.end_position_before_trailing_trivia();
        report.at(start, reason);
        if is_in_final_class {
            report.edit(start, start..end, replacement);
        }
    }
}

fn is_in_final_class(node: Syntax<'_>) -> bool {
    node.ancestors()
        .find_map(|ancestor| ancestor.as_::<ClassDeclSyntax<'_>>())
        .is_some_and(|class| has_modifier(class.modifiers(), Keyword::Final))
}

#[cfg(test)]
mod tests {
    use crate::lint::options::Severity;
    use crate::lint::testing::{fixed, positions, violations};

    const RULE: &str = "non_overridable_class_declaration";

    #[test]
    fn types_in_a_final_class_belong_to_it() {
        let source = "final class A { struct B { class func c() {} } }\n";
        assert_eq!(positions(RULE, source), [(1, 28)]);
    }

    #[test]
    fn a_private_setter_counts_but_fileprivate_does_not() {
        let source = "class A { private(set) class var b = 1; fileprivate class var c = 1 }\n";
        assert_eq!(positions(RULE, source), [(1, 24)]);
    }

    #[test]
    fn the_replacement_keeps_comments() {
        assert_eq!(
            fixed(
                RULE,
                "final class A { private class /* b */ func c() {} }\n"
            ),
            "final class A { private final class /* b */ func c() {} }\n"
        );
    }

    #[test]
    fn an_unknown_modifier_resets_the_configuration() {
        let options = "{severity: error, final_class_modifier: a}";
        let found = violations(RULE, options, "private class func a() {}\n");
        assert_eq!(found[0].severity, Severity::Warning);
    }

    #[test]
    fn keeps_members_of_a_class_that_is_not_final() {
        for source in [
            "class B { private(set) class var a: Int { get { 1 } set {} } }",
            "class B { private class func f() {} }",
        ] {
            assert_eq!(fixed("non_overridable_class_declaration", source), source);
        }
        assert_eq!(
            fixed(
                "non_overridable_class_declaration",
                "final class B { class func f() {} }"
            ),
            "final class B { final class func f() {} }"
        );
    }
}
