use super::Rule;
use crate::lint::attributes::{attribute_name, attributes, has_attribute, has_private_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, ClassDeclSyntax, EnumDeclSyntax, ExtensionDeclSyntax,
    FunctionDeclSyntax, Syntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("redundant_objc_attribute", check);

const REASON: &str = "Objective-C attribute (@objc) is redundant in declaration";
const IMPLYING_OBJC: [&str; 6] = [
    "IBAction",
    "IBOutlet",
    "IBInspectable",
    "GKInspectable",
    "IBDesignable",
    "NSManaged",
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for list in file.nodes::<AttributeListSyntax<'_>>() {
        let Some(attribute) = redundant_attribute(list) else {
            continue;
        };
        let start = attribute.start_position();
        let end = attribute.end_position_before_trailing_trivia();
        let rest = &file.source[end..];
        let blanks = rest.len() - rest.trim_start().len();
        report.at(start, REASON);
        report.edit(start, start..end + blanks, "");
    }
}

fn redundant_attribute(list: AttributeListSyntax<'_>) -> Option<AttributeSyntax<'_>> {
    let attribute = plain_objc(list)?;
    let declaration = list.parent()?;
    let is_redundant = (implies_objc(list) && !declaration.is::<ExtensionDeclSyntax<'_>>())
        || (!declaration.is::<EnumDeclSyntax<'_>>() && is_exposed_by_parent(declaration));
    is_redundant.then_some(attribute)
}

fn plain_objc(list: AttributeListSyntax<'_>) -> Option<AttributeSyntax<'_>> {
    attributes(list).find(|attribute| {
        attribute.left_paren().is_none() && attribute_name(*attribute) == Some("objc")
    })
}

fn implies_objc(list: AttributeListSyntax<'_>) -> bool {
    attributes(list)
        .filter_map(attribute_name)
        .any(|name| IMPLYING_OBJC.contains(&name))
}

fn is_exposed_by_parent(declaration: Syntax<'_>) -> bool {
    let Some(parent) = declaration.ancestors().nth(3) else {
        return false;
    };
    if let Some(class) = parent.as_::<ClassDeclSyntax<'_>>() {
        return has_attribute(class.attributes(), "objcMembers")
            && is_visible_function_or_stored_property(declaration);
    }
    parent
        .as_::<ExtensionDeclSyntax<'_>>()
        .is_some_and(|extension| plain_objc(extension.attributes()).is_some())
}

fn is_visible_function_or_stored_property(declaration: Syntax<'_>) -> bool {
    if let Some(function) = declaration.as_::<FunctionDeclSyntax<'_>>() {
        return !has_private_modifier(function.modifiers());
    }
    declaration
        .as_::<VariableDeclSyntax<'_>>()
        .is_some_and(|variable| {
            !has_private_modifier(variable.modifiers())
                && variable
                    .bindings()
                    .iter()
                    .all(|binding| binding.accessor_block().is_none())
        })
}
#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    #[test]
    fn keeps_comments_behind_the_attribute() {
        let source = "@objcMembers class A {\n    @objc // why\n    func f() {}\n    @objc\n    public func g() {}\n}\n";
        let expected =
            "@objcMembers class A {\n    // why\n    func f() {}\n    public func g() {}\n}\n";
        assert_eq!(fixed("redundant_objc_attribute", source), expected);
    }

    #[test]
    fn needs_a_direct_member_without_a_name() {
        let source = "@objc extension A { @objc(g) func f() {}\nstruct B { @objc var x: Int } }";
        assert!(positions("redundant_objc_attribute", source).is_empty());
    }

    #[test]
    fn skips_computed_and_private_members() {
        let source = "@objcMembers class A {\n@objc var a: Int { 1 }\n@objc private var b = 1\n@objc private(set) var c = 1\n}";
        assert_eq!(positions("redundant_objc_attribute", source), [(4, 1)]);
    }
}
