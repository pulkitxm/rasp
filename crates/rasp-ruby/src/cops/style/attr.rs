use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["attr"],
    autocorrect: true,
    make: |_| Box::new(Attr),
    ..CopDef::new("Style/Attr")
};

struct Attr;

fn is_class_eval(block: Node<'_>) -> bool {
    block.send_node().is_some_and(|send| {
        send.is(Kind::Send)
            && send.child_count() == 2
            && send.is_method_in(&["class_eval", "module_eval"])
    })
}

fn is_allowed_context(node: Node<'_>) -> bool {
    let Some(class) = node.ancestor_of(&[Kind::Class, Kind::Block]) else {
        return false;
    };
    (class.is(Kind::Block) && !is_class_eval(class))
        || class
            .descendants()
            .any(|n| n.is(Kind::Def) && n.is_method("attr"))
}

impl<'a> Cop<'a> for Attr {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let (None, Some(last), Some(selector)) =
            (node.receiver(), arguments.last(), node.loc_selector())
        else {
            return;
        };
        if is_allowed_context(node) {
            return;
        }
        let replacement = if last.is(Kind::True) {
            "attr_accessor"
        } else {
            "attr_reader"
        };
        let message = format!("Do not use `attr`. Use `{replacement}` instead.");
        cx.add(selector, message, |fix| {
            fix.replace(selector, replacement);
            if let [name, setter, ..] = arguments[..]
                && setter.kind().is_boolean()
            {
                fix.remove(cx.range(name.end_pos(), setter.end_pos()));
            }
        });
    }
}
