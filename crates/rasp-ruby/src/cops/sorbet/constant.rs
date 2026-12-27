use crate::ast::Node;
use crate::cop::Cx;

crate::patterns! {
    LET = r"(send (const nil? :T) :let $_ _)";
    DECLARATION = r"{(send nil? {:type_member :type_template} ...) (block (send nil? {:type_member :type_template} ...) ...)}";
    ALIAS = r"{(send (const nil? :T) :type_alias ...) (block (send (const nil? :T) :type_alias ...) ...)}";
}

pub(crate) fn constant_value<'a>(cx: &Cx<'a>, value: Node<'a>) -> Option<Node<'a>> {
    if !cx.all.has_extension("rubocop-sorbet") {
        return Some(value);
    }
    if DECLARATION.matches(value) || ALIAS.matches(value) {
        return None;
    }
    let unwrapped = LET.captures(value).and_then(|found| found[0].node());
    Some(unwrapped.unwrap_or(value))
}
