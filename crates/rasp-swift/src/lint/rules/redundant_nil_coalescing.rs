use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{BinaryOperatorExprSyntax, SyntaxKind};

pub const RULE: Rule = Rule::warning("redundant_nil_coalescing", check).opt_in();

const REASON: &str = "Coalescing operator with right-hand side nil is redundant";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for operator in file.nodes::<BinaryOperatorExprSyntax<'_>>() {
        let is_before_nil = operator.next_sibling().is_some_and(|next| {
            next.kind() == SyntaxKind::NilLiteralExpr && next.next_sibling().is_none()
        });
        if is_before_nil && operator.operator().text() == "??" {
            report.at(operator.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    #[test]
    fn a_double_optional_keeps_its_fallback() {
        let source = "let d: [String: Int?] = [:]\nlet x = d[\"k\"] ?? nil\n";
        assert_eq!(positions("redundant_nil_coalescing", source), [(2, 16)]);
        assert_eq!(fixed("redundant_nil_coalescing", source), source);
    }
}
