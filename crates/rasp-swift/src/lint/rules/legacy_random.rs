use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclReferenceExprSyntax, FunctionCallExprSyntax};

pub const RULE: Rule = Rule::warning("legacy_random", check);

const REASON: &str = "Prefer using `type.random(in:)` over legacy functions";
const LEGACY: [&str; 3] = ["arc4random", "arc4random_uniform", "drand48"];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let called = call
            .called_expression()
            .as_::<DeclReferenceExprSyntax<'_>>();
        if called.is_some_and(|called| LEGACY.contains(&called.base_name().text())) {
            report.at(call.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn needs_a_direct_call() {
        let source = "a.map(arc4random_uniform)\nDarwin.arc4random()\nb + drand48()";
        assert_eq!(positions("legacy_random", source), [(3, 5)]);
    }
}
