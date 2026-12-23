use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::language::{HELPERS, Language, Roles, SUBJECTS};
use crate::kind::Kind;

#[must_use]
pub fn variable_name<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    let language = Language::of(cx);
    let is_definition = |roles: Roles| language.is_own_call(node, roles);
    if !is_definition(HELPERS) && !is_definition(SUBJECTS) {
        return None;
    }
    node.first_argument()
        .filter(|name| name.is_any(&[Kind::Sym, Kind::Dsym, Kind::Str, Kind::Dstr]))
}
