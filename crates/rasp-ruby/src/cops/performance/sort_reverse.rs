use super::sort::Sort;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock],
    autocorrect: true,
    make: |_| Box::new(SortReverse),
    ..CopDef::new("Performance/SortReverse")
};

struct SortReverse;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let sort = Sort::of(node).filter(|sort| sort.is_reversed)?;
    let dot = sort.send.loc_dot()?.source();
    let range = sort.send.loc_selector()?.join(node.loc_end()?);
    let better = format!("sort{dot}reverse");
    cx.add(range, format!("Use `{better}` instead."), |fix| {
        if !cx.keeps_code() {
            fix.replace(range, &better);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for SortReverse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
