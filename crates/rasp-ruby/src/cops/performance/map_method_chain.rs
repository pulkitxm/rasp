use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["map", "collect"],
    make: |_| Box::new(MapMethodChain),
    ..CopDef::new("Performance/MapMethodChain")
};

struct MapMethodChain;

fn symbol(node: Node<'_>) -> Option<&str> {
    let block = node
        .first_argument()
        .filter(|block| block.is(Kind::BlockPass))?;
    block.node(0).filter(|name| name.is(Kind::Sym))?.sym(0)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if cx.is_part_of_ignored_node(node) {
        return None;
    }
    let mut names = vec![symbol(node)?];
    let mut first = node;
    loop {
        let previous = first
            .receiver()
            .filter(|previous| previous.is_call() && previous.is_method_in(&["map", "collect"]))?;
        names.push(symbol(previous)?);
        first = previous;
        let is_chained = |before: Node<'_>| before.is_call() && symbol(before).is_some();
        if !first.receiver().is_some_and(is_chained) {
            break;
        }
    }
    names.reverse();
    let method = first.method_name();
    cx.offense(
        first.loc_selector()?.with_end(node.end_pos()),
        format!(
            "Use `{method} {{ |x| x.{} }}` instead of `{method}` method chain.",
            names.join(".")
        ),
    );
    cx.ignore_node(node);
    Some(())
}

impl<'a> Cop<'a> for MapMethodChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
