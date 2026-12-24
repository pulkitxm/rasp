use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "collect", "compact", "flatten", "map", "reject", "reverse", "rotate", "select", "shuffle",
        "sort", "uniq",
    ],
    make: |_| Box::new(ChainArrayAllocation),
    ..CopDef::new("Performance/ChainArrayAllocation")
};

crate::patterns! {
    CHAIN = r"(send {(send _ ${:first :last :pop :sample :shift} {int lvar ivar cvar gvar send}) (any_block (send _ ${:* :+ :- :collect :collect_concat :compact :drop :drop_while :filter_map :flat_map :flatten :map :reject :reverse :rotate :select :shuffle :sort :take :take_while :transpose :uniq :values_at :|}) ...) (send _ ${:* :+ :- :collect :collect_concat :compact :drop :drop_while :filter_map :flat_map :flatten :map :reject :reverse :rotate :select :shuffle :sort :take :take_while :transpose :uniq :values_at :| :zip :product} ...)} _ ...)";
}

struct ChainArrayAllocation;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = CHAIN.captures(node)?;
    let (receiver, second) = (node.receiver()?, node.method_name());
    let is_lazy = |child: Node<'_>| child.is(Kind::Send) && child.is_method("lazy");
    if node.descendants().any(is_lazy) {
        return None;
    }
    if second == "select"
        && !receiver
            .send_node()
            .is_some_and(|send| !send.has_arguments())
    {
        return None;
    }
    let first = found[0].sym();
    let range = node.loc_selector()?.with_end(node.end_pos());
    cx.offense(
        range,
        format!(
            "Use unchained `{first}` and `{second}!` (followed by `return array` if required) instead of chaining `{first}...{second}`."
        ),
    );
    Some(())
}

impl<'a> Cop<'a> for ChainArrayAllocation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
