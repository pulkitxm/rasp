use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(BindingConstantWithoutTypeAlias),
    ..CopDef::new("Sorbet/BindingConstantWithoutTypeAlias")
};

crate::patterns! {
    OLD_ALIAS = r"(send (const {nil? cbase} :T) :type_alias $_)";
    TYPE = r"(send (const {nil? cbase} :T) {:all :any :class_of :nilable :noreturn :proc :self_type :untyped} ...)";
}

const MESSAGE: &str = "It looks like you're trying to bind a type to a constant. To do this, you \
                       must alias the type using `T.type_alias`.";
const OLD_MESSAGE: &str = "It looks like you're using the old `T.type_alias` syntax. \
                           `T.type_alias` now expects a block.Run Sorbet with the options \
                           \"--autocorrect --error-white-list=5043\" to automatically upgrade to \
                           the new syntax.";

struct BindingConstantWithoutTypeAlias;

fn first_call(node: Node<'_>) -> Node<'_> {
    let mut first = node;
    while let Some(receiver) = first.receiver().filter(|receiver| receiver.is(Kind::Send)) {
        first = receiver;
    }
    first
}

fn is_expression(kind: Node<'_>) -> bool {
    let is_open_hash = kind.is(Kind::Hash) && kind.loc_begin().is_none();
    !is_open_hash && !kind.is_any(&[Kind::BlockPass, Kind::Splat])
}

impl<'a> Cop<'a> for BindingConstantWithoutTypeAlias {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_call = |value: &Node<'_>| value.kind().is_call() || value.kind().is_any_block();
        let Some(value) = node.expression().filter(is_call) else {
            return;
        };
        if let Some(kind) = OLD_ALIAS.captures(value).and_then(|found| found[0].node()) {
            cx.add(value, OLD_MESSAGE, |fix| {
                if is_expression(kind) {
                    fix.replace(value, format!("T.type_alias {{ {} }}", kind.source()));
                }
            });
            return;
        }
        let first = first_call(value);
        if TYPE.matches(first) {
            cx.add(value, MESSAGE, |fix| {
                if first.same(value) || first.is_method("proc") {
                    fix.wrap(value, "T.type_alias { ", " }");
                }
            });
        }
    }
}
