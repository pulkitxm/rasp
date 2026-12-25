use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["any?", "empty?", "none?", "one?", "many?", "present?"],
    autocorrect: true,
    make: |_| Box::new(RedundantFilterChain),
    ..CopDef::new("Style/RedundantFilterChain")
};

struct RedundantFilterChain;

fn filtering_call<'a>(receiver: Node<'a>) -> Option<Node<'a>> {
    let (send, argument_count) = match receiver.send_node() {
        Some(send) => (send, 0),
        None => (receiver, 1),
    };
    let has_block = argument_count == 0
        || send
            .first_argument()
            .is_some_and(|argument| argument.is(Kind::BlockPass));
    (send.is_call()
        && send.is_method_in(&["select", "filter", "find_all"])
        && send.arguments().len() == argument_count
        && has_block)
        .then_some(send)
}

impl<'a> Cop<'a> for RedundantFilterChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.has_arguments() || node.is_block_literal() {
            return;
        }
        let method = node.method_name();
        let replacement = match method {
            "any?" => "any?",
            "empty?" | "none?" => "none?",
            "one?" => "one?",
            "many?" if cx.all.active_support_extensions_enabled() => "many?",
            "present?" if cx.all.active_support_extensions_enabled() => "any?",
            _ => return,
        };
        let Some(receiver) = node.receiver() else {
            return;
        };
        let Some(filter) = filtering_call(receiver) else {
            return;
        };
        let (Some(first), Some(last)) = (filter.loc_selector(), node.loc_selector()) else {
            return;
        };
        let message = format!(
            "Use `{replacement}` instead of `{}.{method}`.",
            filter.method_name()
        );
        cx.add(first.join(last), message, |fix| {
            fix.remove(receiver.range().end().join(last));
            fix.replace(first, replacement);
        });
    }
}
