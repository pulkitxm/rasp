use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub(super) struct ExtensionRule {
    pub(super) is_unnecessary: fn(Node<'_>) -> bool,
    pub(super) message: &'static str,
}

const SCOPES: &[Kind] = &[
    Kind::Begin,
    Kind::Block,
    Kind::Class,
    Kind::Def,
    Kind::Defs,
    Kind::Itblock,
    Kind::Kwbegin,
    Kind::Module,
    Kind::Numblock,
    Kind::Sclass,
];

pub(super) fn is_statement(node: Node<'_>) -> bool {
    node.parent().is_none_or(|parent| {
        parent.is_any(SCOPES) && (!parent.is(Kind::Begin) || parent.loc_begin().is_none())
    })
}

fn is_alone_on_lines(node: Node<'_>) -> bool {
    let range = node.range();
    is_statement(node) && range.begins_its_line() && range.ends_its_line()
}

fn is_receiver_simple(node: Node<'_>) -> bool {
    node.receiver()
        .is_none_or(|receiver| receiver.is_any(&[Kind::Self_, Kind::Const]))
}

impl<'a> Cop<'a> for ExtensionRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if (self.is_unnecessary)(node) {
            cx.add(node, self.message, |fix| {
                if is_alone_on_lines(node) && is_receiver_simple(node) {
                    fix.remove(by_whole_lines(node, true));
                }
            });
        }
    }
}
