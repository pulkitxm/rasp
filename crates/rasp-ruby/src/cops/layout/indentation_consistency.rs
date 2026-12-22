use crate::alignment::{Base, check_alignment};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::display_column;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin, Kind::Kwbegin],
    autocorrect: true,
    make: |_| Box::new(IndentationConsistency),
    ..CopDef::new("Layout/IndentationConsistency")
};

struct IndentationConsistency;

fn modifier_column(node: Node<'_>) -> Option<usize> {
    let modifier = node.node(0).filter(|n| n.is_bare_access_modifier())?;
    let column = display_column(modifier.range());
    node.parent()
        .is_none_or(|parent| column > display_column(parent.range()))
        .then_some(column)
}

fn governed_column<'a>(cx: &Cx<'a>, items: &[Node<'a>]) -> Option<usize> {
    const WIDTH: &str = "Layout/IndentationWidth";
    if !cx.all.cop_enabled(WIDTH) {
        return None;
    }
    items
        .iter()
        .position(|item| {
            cx.comment_config
                .is_enabled_at(WIDTH, item.first_line(), item.first_line())
        })
        .filter(|&index| index > 0)
        .map(|index| display_column(items[index].range()))
}

fn check<'a>(cx: &Cx<'a>, items: &[Node<'a>], base: Option<usize>) {
    let base = base
        .or_else(|| governed_column(cx, items))
        .map_or(Base::First, Base::Column);
    check_alignment(cx, items, base, "Inconsistent indentation detected.");
}

impl<'a> Cop<'a> for IndentationConsistency {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let children: Vec<_> = node.child_nodes().collect();
        if cx.is_style("indented_internal_methods") {
            for group in children.split(|child| child.is_bare_access_modifier()) {
                check(cx, group, None);
            }
        } else {
            let items: Vec<_> = children
                .into_iter()
                .filter(|child| !child.is_bare_access_modifier())
                .collect();
            check(cx, &items, modifier_column(node));
        }
    }
}
