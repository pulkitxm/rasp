use super::preference::{holds_heredoc_text, is_single_value, loses_comment};
use crate::ast::Node;
use crate::cop::{Cop, Cx};
use crate::kind::Kind;

pub(super) struct InDeltaRule {
    pub(super) preferred: &'static str,
}

fn is_other_literal(argument: &Node<'_>) -> bool {
    argument.is_literal() && !argument.is_any(&[Kind::Float, Kind::Int, Kind::Rational])
}

impl InDeltaRule {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let arguments = node.arguments();
        let [expected, actual, rest @ ..] = &arguments[..] else {
            return None;
        };
        if node.receiver().is_some() || !(expected.is(Kind::Float) || actual.is(Kind::Float)) {
            return None;
        }
        let message = rest.first();
        let message_text = message.map_or_default(|text| format!(", 0.001, {}", text.source()));
        let (first, second) = (expected.source(), actual.source());
        let preferred = format!("{}({first}, {second}{message_text})", self.preferred);
        let is_equivalent = rest.len() <= 1
            && arguments.iter().all(|argument| is_single_value(*argument))
            && !arguments[..2].iter().any(is_other_literal)
            && !holds_heredoc_text(node, node.range())
            && !loses_comment(cx, node.range(), None);
        cx.add(node, format!("Prefer using `{preferred}`."), |fix| {
            if is_equivalent && !cx.keeps_code() {
                fix.replace(node, &preferred);
            }
        });
        Some(())
    }
}

impl<'a> Cop<'a> for InDeltaRule {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
