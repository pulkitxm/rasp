use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(NestedTernaryOperator),
    ..CopDef::new("Style/NestedTernaryOperator")
};

struct NestedTernaryOperator;

const MESSAGE: &str =
    "Ternary operators must not be nested. Prefer `if` or `else` constructs instead.";

fn needs_parentheses(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        Kind::Return | Kind::Break | Kind::Next => true,
        Kind::Send | Kind::Csend | Kind::Super | Kind::Yield | Kind::Defined => {
            !parent.is_parenthesized()
                && (parent.is_prefix_not()
                    || parent.first_argument().is_some_and(|arg| arg.same(node)))
        }
        _ => false,
    }
}

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    let space = Space::BOTH.all_whitespace();
    for (key, text) in [(LocKey::Question, "\n"), (LocKey::Colon, "\nelse\n")] {
        if let Some(range) = node.loc(key) {
            fix.replace(with_surrounding_space(range, space), text);
        }
    }
    if let Some(branch) = node.if_branch()
        && branch.is(Kind::Begin)
        && branch.is_parenthesized_call()
        && let Some((open, close)) = branch.loc_begin().zip(branch.loc_end())
    {
        fix.remove(open);
        fix.remove(close);
    }
    if needs_parentheses(node) {
        fix.wrap(node, "(if ", "\nend)");
    } else {
        fix.wrap(node, "if ", "\nend");
    }
}

impl<'a> Cop<'a> for NestedTernaryOperator {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_ternary() {
            return;
        }
        for nested in node.descendants().filter(|n| n.is_ternary()) {
            cx.add(nested, MESSAGE, |fix| {
                if !cx.is_part_of_ignored_node(node) && !node.descendants().any(Node::is_heredoc) {
                    correct(fix, node);
                    cx.ignore_node(node);
                }
            });
        }
    }
}
