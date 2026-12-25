use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

fn receiver_name(receiver: Node<'_>) -> String {
    match receiver.receiver() {
        Some(inner) if !inner.is(Kind::Const) => receiver_name(inner),
        _ if !receiver.is(Kind::Send) => receiver.source().to_owned(),
        Some(inner) => format!("{}.{}", receiver_name(inner), receiver.method_name()),
        None => receiver.method_name().to_owned(),
    }
}

#[must_use]
pub fn is_allowed_receiver(cx: &Cx<'_>, receiver: Node<'_>) -> bool {
    cx.config
        .strings("AllowedReceivers")
        .contains(&receiver_name(receiver))
}
