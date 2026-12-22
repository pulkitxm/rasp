use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    methods: &["then", "yield_self"],
    min_ruby: 26,
    autocorrect: true,
    make: |_| Box::new(ObjectThen),
    ..CopDef::new("Style/ObjectThen")
};

struct ObjectThen;

impl<'a> Cop<'a> for ObjectThen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let send = if node.is_any_block() {
            node.send_node()
                .filter(|send| send.is_method_in(&["then", "yield_self"]))
        } else {
            Some(node).filter(
                |send| matches!(send.arguments()[..], [argument] if argument.is(Kind::BlockPass)),
            )
        };
        let style = cx.style();
        let Some((send, selector)) = send
            .filter(|send| !send.is_method(style))
            .and_then(|send| Some((send, send.loc_selector()?)))
        else {
            return;
        };
        let message = format!("Prefer `{style}` over `{}`.", send.method_name());
        cx.add(selector, message, |fix| {
            let is_ambiguous = style == "then" && send.receiver().is_none();
            fix.replace(selector, if is_ambiguous { "self.then" } else { style });
        });
    }
}
