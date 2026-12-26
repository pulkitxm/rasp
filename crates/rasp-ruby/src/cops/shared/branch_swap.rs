use crate::ast::Node;
use crate::cops::shared::local_names::can_reorder;
use crate::source::Range;

pub fn can_swap(node: Node<'_>, first: Range<'_>, second: Range<'_>) -> bool {
    if !can_reorder(node, node.if_branch(), node.else_branch()) {
        return false;
    }
    if node.is_ternary() {
        return true;
    }
    let is_apart = first.source().starts_with([' ', '\t', '\r', '\n', ';']);
    let ends_condition = if node.is_single_line() {
        node.loc_begin().is_some()
    } else {
        let start = second.source().trim_start_matches([' ', '\t']);
        start.starts_with(['\r', '\n', '#'])
    };
    is_apart && ends_condition
}
