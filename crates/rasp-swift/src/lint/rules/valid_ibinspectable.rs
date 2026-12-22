use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionDeclSyntax, ImplicitlyUnwrappedOptionalTypeSyntax, Keyword, OptionalTypeSyntax,
    PatternBindingSyntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("valid_ibinspectable", check);

const REASON: &str = "@IBInspectable should be applied to variables only, have its type explicit and be of a supported type";
const OBJECT_TYPES: [&str; 6] = [
    "NSColor", "NSImage", "NSString", "String", "UIColor", "UIImage",
];
const VALUE_TYPES: [&str; 20] = [
    "Bool", "CGFloat", "CGPoint", "CGRect", "CGSize", "Double", "Float", "Int", "Int16", "Int32",
    "Int64", "Int8", "NSPoint", "NSRect", "NSSize", "UInt", "UInt16", "UInt32", "UInt64", "UInt8",
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !has_attribute(variable.attributes(), "IBInspectable")
            || has_modifier(variable.modifiers(), Keyword::Static)
            || has_modifier(variable.modifiers(), Keyword::Class)
        {
            continue;
        }
        let specifier = variable.binding_specifier();
        let is_supported = specifier.is_keyword(Keyword::Var)
            && variable
                .bindings()
                .iter()
                .all(|binding| has_supported_type(file, binding));
        let is_in_function = || {
            variable
                .ancestors()
                .any(|ancestor| ancestor.is::<FunctionDeclSyntax<'_>>())
        };
        if !is_supported && !is_in_function() {
            report.at(specifier.start_position(), REASON);
        }
    }
}

fn has_supported_type(file: &File<'_>, binding: PatternBindingSyntax<'_>) -> bool {
    let Some(annotation) = binding.type_annotation() else {
        return false;
    };
    let type_ = annotation.type_();
    let wrapped = type_
        .as_::<OptionalTypeSyntax<'_>>()
        .map(OptionalTypeSyntax::wrapped_type)
        .or_else(|| {
            type_
                .as_::<ImplicitlyUnwrappedOptionalTypeSyntax<'_>>()
                .map(ImplicitlyUnwrappedOptionalTypeSyntax::wrapped_type)
        });
    let name = file.text(*wrapped.unwrap_or(type_));
    OBJECT_TYPES.contains(&name) || (wrapped.is_none() && VALUE_TYPES.contains(&name))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "valid_ibinspectable";

    #[test]
    fn only_objects_may_be_optional() {
        let source = "class A {\n@IBInspectable var a: UIColor!\n@IBInspectable var b: CGFloat?\n@IBInspectable var c: UIImage??\n}";
        assert_eq!(positions(RULE, source), [(3, 16), (4, 16)]);
    }

    #[test]
    fn every_binding_needs_a_type() {
        assert!(positions(RULE, "class A { @IBInspectable var a: Int, b: Int }").is_empty());
        assert_eq!(
            positions(RULE, "class A { @IBInspectable var a: Int, b = 1 }"),
            [(1, 26)]
        );
    }

    #[test]
    fn skips_static_and_local_variables() {
        assert!(positions(RULE, "class A { @IBInspectable static let a = 1 }").is_empty());
        assert!(positions(RULE, "func f() { @IBInspectable let a = 1 }").is_empty());
    }
}
