use crate::ast::Node;

#[must_use]
pub fn percent_type(node: Node<'_>) -> Option<&str> {
    let begin = node.loc_begin()?.source();
    let (last, _) = begin.char_indices().next_back()?;
    begin.starts_with('%').then_some(&begin[..last])
}
