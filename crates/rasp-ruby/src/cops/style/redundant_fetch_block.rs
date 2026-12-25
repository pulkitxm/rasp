use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::frozen_string_literal::is_frozen_string_literals_enabled;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(RedundantFetchBlock),
    ..CopDef::new("Style/RedundantFetchBlock")
};

struct RedundantFetchBlock;

fn is_rails_cache(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.is_method("cache")
        && node
            .receiver()
            .is_some_and(|receiver| receiver.is(Kind::Const) && receiver.sym(1) == Some("Rails"))
}

fn is_convertible_body(cx: &Cx<'_>, body: Option<Node<'_>>) -> bool {
    body.is_none_or(|body| match body.kind() {
        Kind::Const => cx.config.truthy("SafeForConstants"),
        Kind::Str => is_frozen_string_literals_enabled(cx),
        kind => kind.is_basic_literal(),
    })
}

fn is_unappendable(argument: Node<'_>) -> bool {
    argument.is_any(&[Kind::Splat, Kind::ForwardedRestarg])
        || (argument.is(Kind::Hash) && !argument.is_braces())
}

impl<'a> Cop<'a> for RedundantFetchBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node
            .send_node()
            .filter(|send| send.is_call() && send.is_method("fetch"))
        else {
            return;
        };
        let &[key] = send.arguments().as_slice() else {
            return;
        };
        let body = node.body();
        if !node.arguments().is_empty()
            || !is_convertible_body(cx, body)
            || send.receiver().is_some_and(is_rails_cache)
            || is_unappendable(key)
        {
            return;
        }
        let (Some(selector), Some(end)) = (send.loc_selector(), node.loc_end()) else {
            return;
        };
        let key = key.source();
        let good = format!("fetch({key}, {})", body.map_or("nil", Node::source));
        let block = body.map_or_else(
            || "{}".to_owned(),
            |body| format!("{{ {} }}", body.source()),
        );
        let message = format!("Use `{good}` instead of `fetch({key}) {block}`.");
        let range = selector.join(end);
        cx.add(range, message, |fix| fix.replace(range, &good));
    }
}
