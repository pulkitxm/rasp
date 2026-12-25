use crate::ast::Node;
use crate::config::CopConfig;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{is_within, signed};

#[must_use]
pub fn left_hand_side(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node
        .parent()
        .filter(|p| p.is_call() && p.loc_dot().is_some() && !p.is_assignment_method())
    {
        node = parent;
    }
    node
}

#[must_use]
pub fn line_indentation(node: Node<'_>) -> i64 {
    signed(node.range().source_line().indentation())
}

#[must_use]
pub fn correct_indentation(cx: &Cx<'_>, node: Node<'_>) -> i64 {
    let width = signed(cx.indentation_width());
    match keyword_ancestor(node) {
        Some(keyword) if !(keyword.is(Kind::If) && keyword.is_modifier_form()) => {
            let config = cx.all.for_cop("Layout/IndentationWidth");
            width + config.int("Width").unwrap_or(2)
        }
        _ => width,
    }
}

#[must_use]
pub fn keyword_ancestor(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestors().find(|ancestor| {
        ancestor.is_any(&[Kind::For, Kind::If, Kind::While, Kind::Until, Kind::Return])
            && !ancestor.is_ternary()
            && keyword_expression(*ancestor)
                .is_some_and(|expression| is_within(node.range(), expression.range()))
    })
}

#[must_use]
pub fn keyword_expression(node: Node<'_>) -> Option<Node<'_>> {
    node.node(usize::from(node.is(Kind::For)))
}

#[must_use]
pub fn assignment_rhs(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        Kind::Send | Kind::Csend => node.last_argument(),
        Kind::Casgn | Kind::OpAsgn => node.expression(),
        _ => node.last_child().node(),
    }
}

#[must_use]
pub fn assignment_ancestor<'a>(node: Node<'a>, candidate: Range<'a>) -> Option<Node<'a>> {
    let contains =
        |outer: Option<Node<'a>>| outer.is_some_and(|outer| is_within(candidate, outer.range()));
    node.ancestors()
        .take_while(|ancestor| {
            !ancestor.is_any(&[
                Kind::If,
                Kind::While,
                Kind::Until,
                Kind::For,
                Kind::Return,
                Kind::Array,
                Kind::Kwbegin,
            ]) && !(ancestor.is(Kind::Block) && contains(ancestor.body()))
        })
        .find(|ancestor| ancestor.is_assignment() && contains(assignment_rhs(*ancestor)))
}

#[must_use]
pub fn argument_in_method_call(node: Node<'_>, with_parentheses: bool) -> Option<Node<'_>> {
    node.ancestors()
        .take_while(|ancestor| !ancestor.is(Kind::Block))
        .find(|ancestor| {
            ancestor.is(Kind::Send)
                && !ancestor.is_setter_method()
                && (!with_parentheses || ancestor.is_parenthesized())
                && ancestor
                    .arguments()
                    .iter()
                    .any(|argument| is_within(node.range(), argument.range()))
        })
}

#[must_use]
pub fn is_grouping(node: Node<'_>, ancestor: Node<'_>) -> bool {
    let (range, end) = (node.range(), ancestor.loc_end());
    let Some(begin) = ancestor.loc_begin() else {
        return false;
    };
    ancestor.is(Kind::Begin)
        || (ancestor.is(Kind::Send)
            && ancestor.is_parenthesized()
            && range.begin_pos() > begin.begin_pos()
            && end.is_some_and(|end| range.end_pos() < end.end_pos()))
}

#[must_use]
pub fn is_grouped(node: Node<'_>) -> bool {
    node.ancestors().any(|ancestor| is_grouping(node, ancestor))
}

#[must_use]
pub fn operation_description<'a>(node: Node<'a>, candidate: Range<'a>) -> String {
    if let Some(ancestor) = keyword_ancestor(node) {
        let keyword = ancestor.loc_keyword().map_or("", Range::source);
        let kind = if keyword == "for" {
            "collection"
        } else {
            "condition"
        };
        let article = if keyword.starts_with(['i', 'u']) {
            "an"
        } else {
            "a"
        };
        format!("a {kind} in {article} `{keyword}` statement")
    } else if assignment_ancestor(node, candidate).is_some() {
        "an expression in an assignment".to_owned()
    } else {
        "an expression".to_owned()
    }
}

pub fn validate_indentation_width(cop: &str, config: &CopConfig) -> Result<(), String> {
    if config.str("EnforcedStyle") == Some("aligned") && config.truthy("IndentationWidth") {
        return Err(format!(
            "The `{cop}` cop only accepts an `IndentationWidth` configuration parameter when \
             `EnforcedStyle` is `indented`."
        ));
    }
    Ok(())
}
