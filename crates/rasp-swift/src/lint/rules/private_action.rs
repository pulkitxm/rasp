use super::Rule;
use crate::lint::attributes::{has_attribute, has_private_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ExtensionDeclSyntax, FunctionDeclSyntax, Syntax};

pub const RULE: Rule = Rule::warning("private_action", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if has_attribute(function.attributes(), "IBAction")
            && !has_private_modifier(function.modifiers())
            && !function.ancestors().any(is_private_extension)
        {
            report.at(
                function.func_keyword().start_position(),
                "IBActions should be private",
            );
        }
    }
}

fn is_private_extension(node: Syntax<'_>) -> bool {
    node.as_::<ExtensionDeclSyntax<'_>>()
        .is_some_and(|extension| has_private_modifier(extension.modifiers()))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "private_action";

    #[test]
    fn a_private_class_does_not_make_actions_private() {
        let source = "private class A { @IBAction func b() {} }\n";
        assert_eq!(positions(RULE, source), [(1, 29)]);
    }

    #[test]
    fn everything_in_a_private_extension_is_private() {
        let source = "private extension A { class B { @IBAction func c() {} } }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
