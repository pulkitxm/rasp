use crate::ast::Node;
use crate::cops::rspec::final_end::final_end;
use crate::kind::Kind;
use crate::util::by_whole_lines;

#[must_use]
pub fn ends_statement_line(node: Node<'_>) -> bool {
    let line = by_whole_lines(node, false);
    let rest = line.src.slice(node.end_pos(), line.end_pos());
    let rest = rest.trim_start_matches(|c: char| c == ';' || c.is_ascii_whitespace());
    rest.is_empty() || rest.starts_with('#')
}

#[must_use]
pub fn has_own_lines(node: Node<'_>) -> bool {
    node.range().begins_its_line()
        && ends_statement_line(node)
        && (node.loc_end().is_none() || final_end(node).line() <= node.last_line())
}

fn is_in_body_of(node: Node<'_>, parent: Node<'_>) -> bool {
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin => !parent.is_parenthesized(),
        Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::Def
        | Kind::Defs
        | Kind::Class
        | Kind::Module
        | Kind::Sclass => !parent.is_endless() && parent.body().is_some_and(|body| body.same(node)),
        Kind::If => {
            !parent.is_ternary()
                && !parent.is_modifier_form()
                && !parent
                    .condition()
                    .is_some_and(|condition| condition.same(node))
        }
        Kind::When
        | Kind::InPattern
        | Kind::Case
        | Kind::CaseMatch
        | Kind::Rescue
        | Kind::Resbody
        | Kind::Ensure
        | Kind::While
        | Kind::Until
        | Kind::For => has_own_lines(node),
        _ => false,
    }
}

#[must_use]
pub fn is_statement(node: Node<'_>) -> bool {
    node.parent()
        .is_none_or(|parent| is_in_body_of(node, parent))
}
