use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "!=", ">", "empty?", "none?"],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(DirEmpty),
    ..CopDef::new("Style/DirEmpty")
};

struct DirEmpty;

crate::patterns! {
    EMPTY_CHECK = r"
        {
          (send (send (send $(const {nil? cbase} :Dir) :entries $_) :size) {:== :!= :>} (int 2))
          (send (send (send $(const {nil? cbase} :Dir) :children $_) :size) {:== :!= :>} (int 0))
          (send (send $(const {nil? cbase} :Dir) :children $_) :empty?)
          (send (send $(const {nil? cbase} :Dir) :each_child $_) :none?)
        }";
}

impl<'a> Cop<'a> for DirEmpty {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_block_literal() {
            return;
        }
        let Some(captures) = EMPTY_CHECK.captures(node) else {
            return;
        };
        let (Some(constant), Some(argument)) = (captures[0].node(), captures[1].node()) else {
            return;
        };
        let bang = if node.is_method_in(&["!=", ">"]) {
            "!"
        } else {
            ""
        };
        let replacement = format!("{bang}{}.empty?({})", constant.source(), argument.source());
        cx.add(node, format!("Use `{replacement}` instead."), |fix| {
            fix.replace(node, &replacement);
        });
    }
}
