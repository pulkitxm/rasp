use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionDeclSyntax, VariableDeclSyntax};

pub const RULE: Rule = Rule::warning("prohibited_interface_builder", check).opt_in();

const REASON: &str = "Creating views using Interface Builder should be avoided";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if has_attribute(variable.attributes(), "IBOutlet") {
            report.at(variable.binding_specifier().start_position(), REASON);
        }
    }
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if has_attribute(function.attributes(), "IBAction") {
            report.at(function.func_keyword().start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "prohibited_interface_builder";

    #[test]
    fn the_keyword_is_reported() {
        let source = "struct A {\n  @objc @IBOutlet private\n  var b: C?\n}\n";
        assert_eq!(positions(RULE, source), [(3, 3)]);
    }

    #[test]
    fn other_attributes_are_allowed() {
        let source = "@IBDesignable class A { @IBInspectable var b = 1 }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
