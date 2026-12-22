use super::{Lint, Severity};
use crate::ast::{ArithmExpr, ParamExp, WordPart};
use crate::lint::shell::Shell;
use crate::lint::tree::Tree;
use crate::walk::Node;

fn span(index: &ArithmExpr) -> (usize, usize) {
    (index.pos().offset() as usize, index.end().offset() as usize)
}

fn repeated(tree: &Tree<'_>, param: &ParamExp) -> bool {
    let closes = |index| {
        tree.src
            .get(span(index).1..)
            .is_some_and(|rest| rest.starts_with("]["))
    };
    let indexes = param.index.iter().chain(&param.subscripts);
    indexes.take(param.subscripts.len()).any(closes)
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    if lint.shell != Shell::Bash {
        return;
    }
    let tree = lint.tree;
    for id in 0..tree.len() {
        let second = match tree.node(id) {
            Node::Part(WordPart::Param(param)) if !param.short && repeated(tree, param) => {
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
