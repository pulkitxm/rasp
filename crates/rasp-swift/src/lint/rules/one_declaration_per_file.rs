use super::Rule;
use crate::lint::declarations::{is_declaration, type_declarations};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::SyntaxKind;

pub const RULE: Rule = Rule::warning("one_declaration_per_file", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut keywords: Vec<_> = type_declarations(file)
        .filter(|declaration| {
            declaration.node.kind() != SyntaxKind::ExtensionDecl
                && !declaration.node.ancestors().any(is_declaration)
        })
        .map(|declaration| declaration.keyword.start_position())
        .collect();
    keywords.sort_unstable();
    for position in keywords.into_iter().skip(1) {
        report.at(position, "Only a single declaration is allowed in a file");
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "one_declaration_per_file";

    #[test]
    fn declarations_in_statements_count() {
        let source = "class A {}\nif b { class C {} }\nfunc d() { class E {} }\n";
        assert_eq!(positions(RULE, source), [(2, 8)]);
    }

    #[test]
    fn every_branch_of_a_condition_counts() {
        let source = "#if A\nclass B {}\n#else\nclass B {}\n#endif\n";
        assert_eq!(positions(RULE, source), [(4, 1)]);
    }
}
