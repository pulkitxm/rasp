use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Side, Space, with_surrounding_comma, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Kwoptarg],
    autocorrect: true,
    make: |_| Box::new(KeywordParametersOrder),
    ..CopDef::new("Style/KeywordParametersOrder")
};

struct KeywordParametersOrder;

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, required: &[Node<'a>]) {
    let owner = node.ancestor_of(&[Kind::Def, Kind::Defs, Kind::Block]);
    let (Some(owner), Some(arguments)) = (owner, owner.and_then(Node::args_node)) else {
        return;
    };
    let children: Vec<_> = arguments.child_nodes().collect();
    let (Some(first), Some(last)) = (children.first(), children.last()) else {
        return;
    };
    let mut optional = node
        .parent()
        .into_iter()
        .flat_map(Node::child_nodes)
        .filter(|child| child.is(Kind::Kwoptarg));
    if cx.contains_comment(first.range().join(last.range())) || optional.next() != Some(node) {
        return;
    }
    let sources: Vec<_> = required.iter().map(|argument| argument.source()).collect();
    fix.insert_before(node, format!("{}, ", sources.join(", ")));
    if !arguments.is_parenthesized()
        && last.is(Kind::Kwarg)
        && !owner.is(Kind::Block)
        && let Some(last_optional) = children.iter().rfind(|child| child.is(Kind::Kwoptarg))
    {
        fix.insert_after(*last_optional, "\n");
    }
    for argument in required {
        let range = with_surrounding_space(*argument, Space::LEFT.all_whitespace());
        let range = with_surrounding_space(range, Space::RIGHT);
        fix.remove(with_surrounding_comma(range, Side::Left));
    }
}

impl<'a> Cop<'a> for KeywordParametersOrder {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let required: Vec<_> = node
            .right_siblings()
            .into_iter()
            .filter_map(|sibling| sibling.node())
            .filter(|sibling| sibling.is(Kind::Kwarg))
            .collect();
        if required.is_empty() {
            return;
        }
        let message = "Place optional keyword parameters at the end of the parameters list.";
        cx.add(node, message, |fix| correct(cx, fix, node, &required));
    }
}
