use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier, inherits_from};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClassDeclSyntax, FunctionDeclSyntax, IdentifierTypeSyntax, Keyword, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("nsobject_prefer_isequal", check);

const REASON: &str = "NSObject subclasses should implement isEqual instead of ==";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if function.name().text() == "=="
            && has_modifier(function.modifiers(), Keyword::Static)
            && is_member_of_objc_class(function)
            && compares_two_values_of_one_type(file, function)
        {
            report.at(function.start_position(), REASON);
        }
    }
}

fn is_member_of_objc_class(function: FunctionDeclSyntax<'_>) -> bool {
    function
        .ancestors()
        .nth(3)
        .and_then(|parent| parent.as_::<ClassDeclSyntax<'_>>())
        .is_some_and(|class| {
            has_attribute(class.attributes(), "objc")
                || has_attribute(class.attributes(), "objcMembers")
                || inherits_from(class.inheritance_clause(), |name| name == "NSObject")
        })
}

fn compares_two_values_of_one_type<'a>(file: &File<'a>, function: FunctionDeclSyntax<'a>) -> bool {
    let signature = function.signature();
    let returns_bool = signature
        .return_clause()
        .and_then(|clause| clause.type_().as_::<IdentifierTypeSyntax<'_>>())
        .is_some_and(|type_| type_.name().text() == "Bool");
    let parameters: Vec<_> = signature.parameter_clause().parameters().iter().collect();
    let [left, right] = parameters[..] else {
        return false;
    };
    returns_bool
        && left.first_name().text() == "lhs"
        && right.first_name().text() == "rhs"
        && file.text(*left.type_()) == file.text(*right.type_())
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "nsobject_prefer_isequal";

    #[test]
    fn needs_a_direct_member_of_an_objc_class() {
        let function = "static func == (lhs: A, rhs: A) -> Bool { true }";
        let source = format!(
            "class A: B, NSObject {{\n@inlinable {function}\nstruct C {{ {function} }}\n}}"
        );
        assert_eq!(positions(RULE, &source), [(2, 1)]);
        let source = format!("@objcMembers class A: B {{\n{function}\n}}");
        assert_eq!(positions(RULE, &source), [(2, 1)]);
    }

    #[test]
    fn needs_the_usual_parameter_names() {
        let source = "class A: NSObject { static func == (a: A, b: A) -> Bool { true } }";
        assert!(positions(RULE, source).is_empty());
    }
}
