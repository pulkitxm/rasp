use super::forbidden_call::ForbiddenCall;
use crate::ast::Node;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refine", "using"],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| is_refinement(node),
            message: |_| {
                "Do not use Ruby Refinements library as it is not supported by Sorbet.".to_owned()
            },
        })
    },
    ..CopDef::new("Sorbet/Refinement")
};

fn is_refinement(node: Node<'_>) -> bool {
    let is_const = |argument: Node<'_>| argument.is(Kind::Const);
    node.receiver().is_none()
        && node.first_argument().is_some_and(is_const)
        && (node.is_method("using") || is_block_in_module(node))
}

fn is_block_in_module(node: Node<'_>) -> bool {
    let scope = node.block_node().and_then(Node::parent);
    scope.is_some_and(|scope| scope.is(Kind::Module))
}
