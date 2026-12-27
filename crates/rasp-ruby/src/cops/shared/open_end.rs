use crate::ast::Node;
use crate::kind::Kind;

const LOOSE: &[Kind] = &[
    Kind::Defined,
    Kind::Eflipflop,
    Kind::Erange,
    Kind::If,
    Kind::Iflipflop,
    Kind::Irange,
    Kind::MatchPattern,
    Kind::MatchPatternP,
    Kind::Rescue,
    Kind::Super,
    Kind::Yield,
];

fn takes_what_follows(node: Node<'_>) -> bool {
    let is_command = node.has_arguments() && !node.is_parenthesized();
    let is_word = |kind| node.is(kind) && node.loc_operator().is_some_and(|word| word.is("and"));
    if node.is_any(&[Kind::Defined, Kind::Super, Kind::Yield]) {
        return is_command;
    }
    node.is_any(LOOSE)
        || node.is_assignment()
        || is_word(Kind::And)
        || (node.is_call() && (node.is_prefix_not() || (is_command && !node.is_operator_method())))
}

#[must_use]
pub fn has_open_end(node: Node<'_>) -> bool {
    node.each_node()
        .any(|part| part.end_pos() == node.end_pos() && takes_what_follows(part))
}
