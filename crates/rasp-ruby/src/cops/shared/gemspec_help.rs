use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

#[must_use]
pub fn is_specification_new(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.is_method("new")
        && node.receiver().is_some_and(|class| {
            class.is(Kind::Const)
                && class.short_name() == "Specification"
                && class
                    .namespace()
                    .is_some_and(|space| space.is_global_const("Gem"))
        })
}

#[must_use]
pub fn specification_variable(node: Node<'_>) -> Option<&str> {
    if !node.is(Kind::Block) || !node.send_node().is_some_and(is_specification_new) {
        return None;
    }
    let args = node.args_node().filter(|args| args.is(Kind::Args))?;
    let only = args.node(0).filter(|_| args.child_count() == 1)?;
    only.sym(0).filter(|_| only.is(Kind::Arg))
}

#[must_use]
pub fn block_variable<'a>(cx: &Cx<'a>) -> Option<&'a str> {
    cx.root?.each_node().find_map(specification_variable)
}

fn is_specification_variable(node: Node<'_>, variable: Option<&str>) -> bool {
    node.is(Kind::Lvar)
        && node
            .sym(0)
            .is_some_and(|name| matches!(name, "_1" | "it") || variable == Some(name))
}

#[must_use]
pub fn assignment_method_declarations<'a>(cx: &Cx<'a>) -> Vec<Node<'a>> {
    let variable = block_variable(cx);
    cx.root
        .into_iter()
        .flat_map(Node::each_node)
        .filter(|node| {
            node.is(Kind::Send)
                && node.is_assignment_method()
                && node
                    .receiver()
                    .is_some_and(|receiver| is_specification_variable(receiver, variable))
        })
        .collect()
}

#[must_use]
pub fn indexed_assignment_declarations<'a>(cx: &Cx<'a>) -> Vec<(Node<'a>, &'a str, Node<'a>)> {
    let variable = block_variable(cx);
    cx.root
        .into_iter()
        .flat_map(Node::each_node)
        .filter(|node| node.is(Kind::Send) && node.is_method("[]=") && node.child_count() == 4)
        .filter_map(|node| {
            let attribute = node.receiver().filter(|attribute| {
                attribute.is(Kind::Send)
                    && attribute.child_count() == 2
                    && attribute
                        .receiver()
                        .is_some_and(|receiver| is_specification_variable(receiver, variable))
            })?;
            let key = node.node(2).filter(|key| key.is_literal())?;
            Some((node, attribute.method_name(), key))
        })
        .collect()
}
