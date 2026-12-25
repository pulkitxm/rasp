use super::sort::Sort;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock],
    autocorrect: true,
    make: |_| Box::new(RedundantSortBlock),
    ..CopDef::new("Performance/RedundantSortBlock")
};

struct RedundantSortBlock;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let sort = Sort::of(node).filter(|sort| !sort.is_reversed)?;
    let range = sort.send.loc_selector()?.join(node.loc_end()?);
    cx.add(range, "Use `sort` without block.", |fix| {
        fix.replace(range, "sort")
    });
    Some(())
}

impl<'a> Cop<'a> for RedundantSortBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
