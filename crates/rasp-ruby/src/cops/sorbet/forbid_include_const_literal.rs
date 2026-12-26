use super::lost_comments::has_comment_inside;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["extend", "include", "prepend"],
    autocorrect: true,
    make: |_| Box::new(ForbidIncludeConstLiteral),
    ..CopDef::new("Sorbet/ForbidIncludeConstLiteral")
};

struct ForbidIncludeConstLiteral;

fn dynamic_module(node: Node<'_>) -> Option<Node<'_>> {
    let arguments = node.arguments();
    let [module] = arguments[..] else {
        return None;
    };
    let is_dynamic = node.receiver().is_none() && !module.is_any(&[Kind::Const, Kind::Self_]);
    is_dynamic.then_some(module)
}

fn is_in_module(node: Node<'_>) -> bool {
    let is_wrapper = |scope: &Node<'_>| scope.is_any(&[Kind::Begin, Kind::Block]);
    let scope = node.ancestors().find(|scope| !is_wrapper(scope));
    scope.is_some_and(|scope| scope.is_any(&[Kind::Module, Kind::Class, Kind::Sclass]))
}

fn keeps_blocks(node: Node<'_>, module: Node<'_>) -> bool {
    let has_other_owner = node.block_node().is_some_and(Node::is_braces);
    let gains_block = node.is_parenthesized_call() && module.is_any_block() && module.is_do();
    !has_other_owner && !gains_block
}

impl<'a> Cop<'a> for ForbidIncludeConstLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(module) = dynamic_module(node).filter(|_| is_in_module(node)) else {
            return;
        };
        let method = node.method_name();
        let message = format!("`{method}` must only be used with constant literals as arguments");
        cx.add(node, message, |fix| {
            if keeps_blocks(node, module) && !has_comment_inside(cx, node) {
                fix.replace(node, format!("T.unsafe(self).{method} {}", module.source()));
            }
        });
    }
}
