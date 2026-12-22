use super::Rule;
use crate::lint::calls::called_node;
use crate::lint::file::File;
use crate::lint::layout::starts_line;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    FunctionCallExprSyntax, MemberAccessExprSyntax, Syntax, SyntaxKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("multiline_function_chains", check).opt_in();

const REASON: &str = "Chained function calls should be either on the same line, or one per line";

struct Link<'a> {
    period: TokenSyntax<'a>,
    starts_line: bool,
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if is_called_again(*call) {
            continue;
        }
        let links = links(call);
        let line = |link: &Link<'_>| file.line_number(link.period.start_position());
        let is_multiline = links
            .windows(2)
            .any(|pair| line(&pair[0]) != line(&pair[1]));
        let Some((_, followers)) = links.split_last().filter(|_| is_multiline) else {
            continue;
        };
        for link in followers.iter().filter(|link| !link.starts_line) {
            report.at(link.period.start_position(), REASON);
        }
    }
}

fn is_called_again(call: Syntax<'_>) -> bool {
    let mut node = call;
    while let Some(parent) = node.parent() {
        if called_node(parent) != Some(node) {
            return false;
        }
        if parent.kind() == SyntaxKind::FunctionCallExpr {
            return true;
        }
        node = parent;
    }
    false
}

fn links(call: FunctionCallExprSyntax<'_>) -> Vec<Link<'_>> {
    let mut links = Vec::new();
    let mut link = None;
    let mut node = Some(*call);
    while let Some(current) = node {
        if current.kind() == SyntaxKind::FunctionCallExpr {
            links.extend(link.take());
        } else if let Some(access) = current.as_::<MemberAccessExprSyntax<'_>>() {
            let period = access.period();
            let link = link.get_or_insert(Link {
                period,
                starts_line: false,
            });
            link.starts_line |= starts_line(period);
        }
        node = called_node(current);
    }
    links.extend(link);
    links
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
        assert_marked(RULE, "", "a.b()\n  .c.d()\n  .e?[0]!.f()");
        assert_marked(RULE, "", "a.b()\n  .c()?.d↓.e()");
    }

    #[test]
    fn calls_in_arguments_are_chains_of_their_own() {
        assert_marked(RULE, "", "a.b(\n  c.d().e()\n)");
        assert_marked(RULE, "", "a.b {\n  c.d()\n    .e()↓.f()\n}↓.g()");
    }
}
