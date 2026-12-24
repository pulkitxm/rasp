use super::Rule;
use crate::lint::calls::called_node;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionCallExprSyntax, GenericSpecializationExprSyntax, LabeledExprSyntax,
    SubscriptCallExprSyntax, Syntax, SyntaxKind,
};

pub const RULE: Rule = Rule::warning("multiline_function_chains", check).opt_in();

const REASON: &str = "Chained function calls should be either on the same line, or one per line";

struct Link {
    period: usize,
    starts_line: bool,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let calls = file.nodes::<FunctionCallExprSyntax<'_>>().map(|call| *call);
    let subscripts = file
        .nodes::<SubscriptCallExprSyntax<'_>>()
        .map(|call| *call);
    for node in calls.chain(subscripts) {
        if is_called_again(node) {
            continue;
        }
        let links = links(file, node);
        let line = |link: &Link| file.line_number(link.period);
        let is_multiline = links
            .array_windows()
            .any(|[link, next]| line(link) != line(next));
        let Some((_, followers)) = links.split_last().filter(|_| is_multiline) else {
            continue;
        };
        for link in followers.iter().filter(|link| !link.starts_line) {
            report.at(link.period, REASON);
        }
    }
}

fn callee(node: Syntax<'_>) -> Option<Syntax<'_>> {
    node.as_::<GenericSpecializationExprSyntax<'_>>()
        .map_or_else(|| called_node(node), |generic| Some(*generic.expression()))
}

fn is_call(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::FunctionCallExpr | SyntaxKind::SubscriptCallExpr
    )
}

fn is_called_again(call: Syntax<'_>) -> bool {
    let mut node = call;
    while let Some(parent) = node.parent() {
        if callee(parent) != Some(node) {
            return false;
        }
        if is_call(parent) {
            return true;
        }
        node = parent;
    }
    false
}

fn links(file: &File<'_>, call: Syntax<'_>) -> Vec<Link> {
    let mut links = Vec::new();
    let mut call = call;
    while let Some(called) = callee(call) {
        let mut inner = called;
        while !is_call(inner)
            && let Some(next) = callee(inner)
        {
            inner = next;
        }
        let start = if is_call(inner) {
            inner
                .last_token()
                .map_or(call.start_position(), |token| token.start_position())
        } else if holds_a_call(inner) {
            break;
        } else {
            called.start_position()
        };
        let range = start..called.end_position_before_trailing_trivia();
        links.extend(Link::last_in(file.part(range), start));
        if !is_call(inner) {
            break;
        }
        call = inner;
    }
    links
}

fn holds_a_call(node: Syntax<'_>) -> bool {
    match node.kind() {
        SyntaxKind::ArrayExpr | SyntaxKind::DictionaryExpr | SyntaxKind::ClosureExpr => false,
        SyntaxKind::LabeledExprList if node.children().count() > 1 => false,
        SyntaxKind::LabeledExpr if node.child(LabeledExprSyntax::LABEL).is_some() => false,
        _ => is_call(node) || node.children().any(holds_a_call),
    }
}

impl Link {
    fn last_in(name: &str, start: usize) -> Option<Self> {
        let starts_line = name.match_indices('.').any(|(index, _)| {
            name.get(..index).is_some_and(|before| {
                before
                    .chars()
                    .rev()
                    .take_while(|character| character.is_whitespace())
                    .any(|character| character == '\n')
            })
        });
        Some(Self {
            period: start + name.rfind('.')?,
            starts_line,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "multiline_function_chains";

    #[test]
    fn every_chain_is_reported_once() {
        assert_marked(RULE, "", "a.b()\n  .c()↓.d()\n  .e()↓.f()");
    }

    #[test]
    fn properties_belong_to_the_next_call() {
        assert_marked(RULE, "", "a.b()\n  .c.d()\n  .e?[0]!↓.f()");
        assert_marked(RULE, "", "a.b()\n  .c()?.d↓.e()");
    }

    #[test]
    fn subscripts_and_generic_calls_are_links() {
        assert_marked(RULE, "", "a.b[\n  c\n]↓.d()");
        assert_marked(RULE, "", "a.b(1)\n  .c<D.E>(1)↓.f()");
        assert_marked(RULE, "", "a(\n  1\n).b()");
    }

    #[test]
    fn a_call_in_parentheses_ends_the_chain() {
        assert_marked(RULE, "", "(a.b()).c().d()\n  .e()↓.f()");
        assert_marked(RULE, "", "(d: a.b()).c()\n  .e()↓.f()");
    }

    #[test]
    fn calls_in_arguments_are_chains_of_their_own() {
        assert_marked(RULE, "", "a.b(\n  c.d().e()\n)");
        assert_marked(RULE, "", "a.b {\n  c.d()\n    .e()↓.f()\n}↓.g()");
    }
}
