use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["any?", "all?", "none?", "one?"],
    autocorrect: true,
    make: |_| Box::new(PredicateWithKind),
    ..CopDef::new("Style/PredicateWithKind")
};

struct PredicateWithKind;

fn block_argument_name<'a>(block: Node<'a>) -> Option<&'a str> {
    match block.kind() {
        Kind::Block => block
            .args_node()
            .filter(|args| args.child_count() == 1)?
            .node(0)
            .filter(|argument| argument.is(Kind::Arg))?
            .sym(0),
        Kind::Numblock => (block.child(1).int() == Some(1)).then_some("_1"),
        _ => Some("it"),
    }
}

fn checked_kind<'a>(block: Node<'a>) -> Option<Node<'a>> {
    let check = block.body().filter(|body| {
        body.is(Kind::Send)
            && body.child_count() == 3
            && body.is_method_in(&["is_a?", "kind_of?", "instance_of?"])
    })?;
    let receiver = check
        .receiver()
        .filter(|receiver| receiver.is(Kind::Lvar))?;
    (receiver.sym(0) == Some(block_argument_name(block)?)).then(|| check.node(2))?
}

impl<'a> Cop<'a> for PredicateWithKind {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(block) = node.block_node() else {
            return;
        };
        let (Some(kind), Some(selector)) = (checked_kind(block), node.loc_selector()) else {
            return;
        };
        let method = node.method_name();
        let replacement = format!("{method}({})", kind.source());
        let message = format!("Prefer `{replacement}` to `{method} {{ ... }}` with a kind check.");
        cx.add(block, message, |fix| {
            fix.replace(selector.with_end(block.end_pos()), replacement);
        });
    }
}
