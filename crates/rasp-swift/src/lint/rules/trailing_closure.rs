use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, ForStmtSyntax, FunctionCallExprSyntax, LabeledExprSyntax, Syntax,
    SyntaxCollection, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("trailing_closure", check).opt_in();

const REASON: &str = "Trailing closure syntax should be used whenever possible";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let only_single = options.bool("only_single_muted_parameter", false);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(closure) = last_closure(call, only_single) else {
            continue;
        };
        if is_in_condition(*call) {
            continue;
        }
        report.at(closure.start_position(), REASON);
    }
}

fn last_closure(
    call: FunctionCallExprSyntax<'_>,
    only_single: bool,
) -> Option<ClosureExprSyntax<'_>> {
    let arguments = call.arguments();
    let argument = arguments.last()?;
    let closure = argument.expression().as_::<ClosureExprSyntax<'_>>()?;
    let is_single = arguments.len() == 1 && argument.label().is_none();
    let follows_closure = argument
        .previous_sibling()
        .and_then(|before| before.as_::<LabeledExprSyntax<'_>>())
        .is_some_and(|before| before.expression().is::<ClosureExprSyntax<'_>>());
    (call.trailing_closure().is_none() && !follows_closure && (is_single || !only_single))
        .then_some(closure)
}

fn is_in_condition(call: Syntax<'_>) -> bool {
    let mut child = call;
    call.ancestors().any(|parent| {
        let index = child.index_in_parent();
        child = parent;
        match parent.kind() {
            SyntaxKind::ConditionElement => true,
            SyntaxKind::ForStmt => index != ForStmtSyntax::BODY,
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "trailing_closure";

    #[test]
    fn a_closure_stays_the_argument_it_is() {
        for source in [
            "load(onFailure: { retry() })",
            "f({ mine() })",
            "xs.map({ $0 })",
            "a = b({ c } ) ? d(e, f: { g }) : h // i",
            "a(\n  b: {\n    c(d, { e })\n  }\n)\n",
        ] {
            assert!(!positions(RULE, source).is_empty(), "{source}");
            assert_eq!(fixed(RULE, source), source);
        }
    }

    #[test]
    fn everything_in_a_condition_is_free() {
        let source = "if a({ if b { c({ d }) } }) { e({ f }) }";
        assert_eq!(positions(RULE, source), [(1, 33)]);
    }

    #[test]
    fn only_a_single_argument_without_a_label_can_be_wanted() {
        let options = "{only_single_muted_parameter: true}";
        let source = "a({ b })\nc(d: { e })\nf(g, { h })";
        assert_eq!(positions_with(RULE, options, source), [(1, 3)]);
    }
}
