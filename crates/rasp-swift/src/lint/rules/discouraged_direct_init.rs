use rustc_hash::FxHashSet;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("discouraged_direct_init", check);

const REASON: &str = "Discouraged direct initialization of types that can be harmful";
const TYPES: [&str; 3] = ["Bundle", "NSError", "UIDevice"];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let types = options
        .strings("types")
        .unwrap_or_else(|| TYPES.map(str::to_owned).to_vec());
    let discouraged: FxHashSet<String> = types
        .into_iter()
        .flat_map(|name| [format!("{name}.init"), name])
        .collect();
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if call.arguments().is_empty()
            && call.trailing_closure().is_none()
            && discouraged.contains(file.text(*call.called_expression()))
        {
            report.at(call.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "discouraged_direct_init";

    #[test]
    fn needs_a_call_without_arguments() {
        assert_eq!(
            positions(RULE, "NSError ()\nBundle.init().foo()"),
            [(1, 1), (2, 1)]
        );
        assert!(positions(RULE, "Bundle {}\nFoundation.Bundle()").is_empty());
    }

    #[test]
    fn reads_the_types() {
        let source = "Foo()\nFoo.init()\nBar()\nBar.init()\nBundle()";
        assert_eq!(
            positions_with(RULE, "{types: [Foo, Bar.init]}", source),
            [(1, 1), (2, 1), (4, 1)]
        );
    }
}
