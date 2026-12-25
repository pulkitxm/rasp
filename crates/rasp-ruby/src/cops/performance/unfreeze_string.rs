use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["dup", "new"],
    min_ruby: 23,
    autocorrect: true,
    make: |_| Box::new(UnfreezeString),
    ..CopDef::new("Performance/UnfreezeString")
};

crate::patterns! {
    DUP = r"(send {str dstr} :dup)";
    NEW = r"{(send (const nil? :String) :new {str dstr}) (send (const nil? :String) :new)}";
}

struct UnfreezeString;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let text = if NEW.matches(node) {
        node.first_argument().map_or("''", Node::source)
    } else if cx.ruby <= 32 && DUP.matches(node) {
        node.receiver()?.source()
    } else {
        return None;
    };
    cx.add(
        node,
        "Use unary plus to get an unfrozen string literal.",
        |fix| {
            let is_operand = node.parent().is_some_and(|parent| parent.is(Kind::Send));
            fix.replace(
                node,
                if is_operand {
                    format!("(+{text})")
                } else {
                    format!("+{text}")
                },
            );
        },
    );
    Some(())
}

impl<'a> Cop<'a> for UnfreezeString {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
