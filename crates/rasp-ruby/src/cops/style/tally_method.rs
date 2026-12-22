use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each_with_object", "transform_values"],
    min_ruby: 27,
    autocorrect: true,
    make: |_| Box::new(TallyMethod),
    ..CopDef::new("Style/TallyMethod")
};

crate::patterns! {
    EACH_WITH_OBJECT = r"{
        (block
            (call _ :each_with_object (send (const {nil? cbase} :Hash) :new (int 0)))
            (args (arg _elem) (arg _hash))
            (op_asgn (send (lvar _hash) :[] (lvar _elem)) :+ (int 1)))
        (numblock
            (call _ :each_with_object (send (const {nil? cbase} :Hash) :new (int 0)))
            2
            (op_asgn (send (lvar :_2) :[] (lvar :_1)) :+ (int 1)))
    }";
    GROUP_BY_ITSELF = r"{
        (call _ :group_by (block_pass (sym :itself)))
        (block (call _ :group_by) (args (arg _x)) (lvar _x))
        (numblock (call _ :group_by) 1 (lvar :_1))
        (itblock (call _ :group_by) :it (lvar :it))
    }";
    COUNTING_BLOCK = r"{
        (block (call _ :transform_values) (args (arg _v)) (send (lvar _v) {:count :size :length}))
        (numblock (call _ :transform_values) 1 (send (lvar :_1) {:count :size :length}))
        (itblock (call _ :transform_values) :it (send (lvar :it) {:count :size :length}))
    }";
}

struct TallyMethod;

fn is_counting_symbol(node: Node<'_>) -> bool {
    node.child_count() == 3
        && node
            .first_argument()
            .filter(|argument| argument.is(Kind::BlockPass))
            .and_then(|argument| argument.node(0))
            .is_some_and(|name| {
                name.is(Kind::Sym) && matches!(name.sym(0), Some("count" | "size" | "length"))
            })
}

fn report<'a>(cx: &Cx<'a>, call: Node<'a>, end: Node<'a>, message: &str) {
    if let Some(selector) = call.loc_selector() {
        cx.add(selector, message, |fix| {
            fix.replace(selector.join(end.range().end()), "tally");
        });
    }
}

impl<'a> Cop<'a> for TallyMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let block = node.block_node();
        if node.is_method("each_with_object") {
            if let Some(block) = block.filter(|block| EACH_WITH_OBJECT.matches(*block)) {
                let message = "Use `tally` instead of `each_with_object`.";
                report(cx, node, block, message);
            }
            return;
        }
        let Some(group) = node
            .receiver()
            .filter(|receiver| GROUP_BY_ITSELF.matches(*receiver))
        else {
            return;
        };
        let end = if is_counting_symbol(node) {
            Some(node)
        } else {
            block.filter(|block| COUNTING_BLOCK.matches(*block))
        };
        if let Some(end) = end {
            let call = group.send_node().unwrap_or(group);
            let message = "Use `tally` instead of `group_by` and `transform_values`.";
            report(cx, call, end, message);
        }
    }
}
