use super::Rule;
use crate::lint::attributes::{attribute_name, attributes, has_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{AttributeSyntax, FunctionDeclSyntax, Keyword};

pub const RULE: Rule = Rule::error("dynamic_inline", check);

const REASON: &str = "Avoid using 'dynamic' and '@inline(__always)' together";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if has_modifier(function.modifiers(), Keyword::Dynamic)
            && attributes(function.attributes()).any(is_always_inlined)
        {
            report.at(function.func_keyword().start_position(), REASON);
        }
    }
}

fn is_always_inlined(attribute: AttributeSyntax<'_>) -> bool {
    attribute_name(attribute) == Some("inline")
        && attribute
            .arguments()
            .is_some_and(|arguments| arguments.tokens().any(|token| token.text() == "__always"))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn checks_functions_only() {
        let source = "class A {\n@inline( __always ) @objc\ndynamic // why\nfunc f() {}\n@inline(__always) dynamic var x: Int { 1 }\n}";
        assert_eq!(positions("dynamic_inline", source), [(4, 1)]);
    }
}
