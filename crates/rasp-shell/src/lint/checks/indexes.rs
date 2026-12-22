use super::{Lint, Severity};
use crate::ast::{ArithmExpr, WordPart};
use crate::lint::shell::Shell;
use crate::walk::Node;

fn span(index: &ArithmExpr) -> (usize, usize) {
    (index.pos().offset() as usize, index.end().offset() as usize)
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    if lint.shell != Shell::Bash {
        return;
    }
    let tree = lint.tree;
    for id in 0..tree.len() {
        let second = match tree.node(id) {
            Node::Part(WordPart::Param(param)) if !param.short && !param.subscripts.is_empty() => {
                Some(tree.span(id))
            }
            Node::Assign(assign) => assign.subscripts.first().map(span),
            Node::Elem(elem) => elem.subscripts.first().map(span),
            _ => None,
        };
        if let Some(span) = second {
            lint.span(
                2180,
                Severity::Warning,
                span,
                "Bash arrays have one index only. Build one key from both, such as `a[$i,$j]`.",
            );
        }
    }
}
