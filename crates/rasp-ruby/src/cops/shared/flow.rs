use crate::ast::Node;
use crate::kind::Kind;

#[must_use]
pub fn is_terminating_call(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node
            .receiver()
            .is_none_or(|receiver| receiver.is_global_const("Kernel"))
        && node.is_method_in(&["raise", "fail", "throw", "exit", "exit!", "abort"])
}

pub fn is_every_branch<'a>(node: Node<'a>, mut check: impl FnMut(Node<'a>) -> bool) -> bool {
    match node.kind() {
        Kind::If => node
            .if_branch()
            .zip(node.else_branch())
            .is_some_and(|(first, second)| check(first) && check(second)),
        Kind::Case | Kind::CaseMatch => {
            node.else_branch().is_some_and(&mut check)
                && node
                    .when_branches()
                    .into_iter()
                    .all(|branch| branch.body().is_some_and(&mut check))
        }
        _ => false,
    }
}
