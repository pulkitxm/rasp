use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

#[must_use]
pub fn is_rescue_modifier<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.is(Kind::Resbody)
        && node.loc_keyword().is_some_and(|keyword| {
            cx.first_token_of(keyword)
                .is_some_and(|token| token.is_rescue_modifier() && token.range(cx.src) == keyword)
        })
}
