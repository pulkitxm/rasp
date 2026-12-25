use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["select", "filter"],
    min_ruby: 27,
    make: |_| Box::new(SelectMap),
    ..CopDef::new("Performance/SelectMap")
};

struct SelectMap;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if node
        .first_argument()
        .is_some_and(|first| !first.is(Kind::BlockPass))
    {
        return None;
    }
    let parent = node.parent()?;
    let map = if parent.is(Kind::Block) {
        parent.parent()?
    } else {
        parent
    };
    if !map.is_call() || !map.is_method("map") {
        return None;
    }
    let block = map.parent().filter(|block| block.is(Kind::Block));
    let range = node
        .loc_selector()?
        .with_end(block.unwrap_or(map).end_pos());
    let method = node.method_name();
    cx.offense(
        range,
        format!("Use `filter_map` instead of `{method}.map`."),
    );
    Some(())
}

impl<'a> Cop<'a> for SelectMap {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
