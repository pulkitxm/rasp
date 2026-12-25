use super::Rule;
use crate::lint::attributes::attribute_name;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{AttributeSyntax, Syntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("ibinspectable_in_extension", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for attribute in file.nodes::<AttributeSyntax<'_>>() {
        if attribute_name(attribute) == Some("IBInspectable")
            && !attribute.ancestors().any(hides_extension)
        {
            report.at(
                attribute.start_position(),
                "Extensions shouldn't add @IBInspectable properties",
            );
        }
    }
}

fn hides_extension(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::SubscriptDecl
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn types_in_extensions_are_ignored() {
        let source = "extension A { struct B { @IBInspectable var c: Int { 1 } } }\n";
        assert!(positions("ibinspectable_in_extension", source).is_empty());
    }

    #[test]
    fn the_attribute_is_reported() {
        let source = "extension A { @objc @IBInspectable var b: Int { 1 } }\n";
        assert_eq!(positions("ibinspectable_in_extension", source), [(1, 21)]);
    }
}
