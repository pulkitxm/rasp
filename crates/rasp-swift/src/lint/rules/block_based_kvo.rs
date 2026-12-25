use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionDeclSyntax, Keyword, SyntaxCollection};

pub const RULE: Rule = Rule::warning("block_based_kvo", check);

const REASON: &str =
    "Prefer the new block based KVO API with keypaths when using Swift 3.2 or later";
const LABELS: [&str; 4] = ["forKeyPath", "of", "change", "context"];
const TYPES: [&[&str]; 4] = [
    &["String?"],
    &["Any?"],
    &[
        "[NSKeyValueChangeKey:Any]?",
        "Dictionary<NSKeyValueChangeKey,Any>?",
    ],
    &["UnsafeMutableRawPointer?"],
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if function.name().text() == "observeValue"
            && has_modifier(function.modifiers(), Keyword::Override)
            && has_observer_signature(file, function)
        {
            report.at(function.func_keyword().start_position(), REASON);
        }
    }
}

fn has_observer_signature<'a>(file: &File<'a>, function: FunctionDeclSyntax<'a>) -> bool {
    let parameters = function.signature().parameter_clause().parameters();
    parameters.len() == LABELS.len()
        && parameters.iter().zip(LABELS.into_iter().zip(TYPES)).all(
            |(parameter, (label, types))| {
                let type_ = file.text(*parameter.type_()).replace(' ', "");
                parameter.first_name().text() == label && types.contains(&type_.as_str())
            },
        )
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn needs_an_override_with_the_exact_types() {
        let parameters = "forKeyPath k: String?, of o: Any?, change: [ NSKeyValueChangeKey:Any ]?, context: UnsafeMutableRawPointer?";
        let source = format!("override func observeValue({parameters}) {{}}");
        assert_eq!(positions("block_based_kvo", &source), [(1, 10)]);
        let source = format!("func observeValue({parameters}) {{}}");
        assert!(positions("block_based_kvo", &source).is_empty());
        let source = format!(
            "override func observeValue({}) {{}}",
            parameters.replace("Any?", "Any")
        );
        assert!(positions("block_based_kvo", &source).is_empty());
    }
}
