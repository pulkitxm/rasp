use super::{args_begin, is_args_parenthesized};
use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::reparse::{Reparse, Tree};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;
use crate::util::{Space, with_surrounding_space};

pub fn check<'a>(cx: &Cx<'a>, pending: &[Node<'a>]) {
    let mut reparse = Reparse::new(str::to_owned, |kind, children| Tree::Node(kind, children));
    for node in reparse.verified(cx, pending, |fix, node| correct(cx, fix, node)) {
        if let Some((begin, end)) = node.loc_begin().zip(node.loc_end()) {
            let message = "Omit parentheses for method calls with arguments.";
            cx.add(begin.join(end), message, |fix| correct(cx, fix, node));
        }
    }
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some((begin, end)) = args_begin(cx, node).zip(node.loc_end()) else {
        return;
    };
    if is_opened_at_line_end(node) {
        let range = with_surrounding_space(begin, Space::RIGHT.no_newlines());
        fix.replace(range, " \\");
    } else {
        fix.replace(begin, " ");
    }
    fix.remove(end);
}

fn is_opened_at_line_end(node: Node<'_>) -> bool {
    node.is_multiline()
        && node.loc_begin().is_some_and(|begin| {
            let line_end = begin.src.line_end(begin.line());
            begin.src.slice(begin.end_pos(), line_end).is_blank()
        })
}

pub fn is_omittable<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.is_parenthesized()
        && !is_inside_endless_method(node)
        && !needs_parentheses_for_value_omission(node)
        && !node.is_implicit_call()
        && !node.is_operator_method()
        && !is_parent(node, &[Kind::Const, Kind::When])
        && !is_legitimate(cx, node)
        && !is_allowed_camel_case(cx, node)
        && !(cx.config.truthy("AllowParenthesesInStringInterpolation") && is_interpolated(node))
        && !has_code_after_closing_parenthesis(node)
        && !has_comment_before_arguments(cx, node)
        && !is_args_parenthesized(cx, node)
}

fn is_parent(node: Node<'_>, kinds: &[Kind]) -> bool {
    node.parent().is_some_and(|parent| parent.is_any(kinds))
}

fn is_inside_endless_method(node: Node<'_>) -> bool {
    node.has_arguments()
        && node
            .ancestors()
            .any(|ancestor| ancestor.is_any_def() && ancestor.is_endless())
}

fn needs_parentheses_for_value_omission(node: Node<'_>) -> bool {
    let has_omission = node.last_argument().is_some_and(|argument| {
        argument.is(Kind::Hash)
            && argument
                .pairs()
                .last()
                .is_some_and(|pair| pair.is_value_omission())
    });
    has_omission
        && (!is_last_expression(node)
            || node
                .parent()
                .is_some_and(|parent| parent.kind().is_conditional() || parent.is_single_line()))
}

fn is_last_expression(node: Node<'_>) -> bool {
    match node.parent() {
        Some(parent) if parent.is_assignment() => parent.right_sibling().is_none(),
        _ => node.right_sibling().is_none(),
    }
}

fn is_allowed_camel_case(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.is_camel_case_method()
        && (!node.has_arguments() || cx.config.truthy("AllowParenthesesInCamelCaseMethod"))
}

fn is_interpolated(node: Node<'_>) -> bool {
    node.ancestors()
        .skip_while(|ancestor| !ancestor.is(Kind::Begin))
        .any(|ancestor| ancestor.is(Kind::Dstr))
}

fn has_code_after_closing_parenthesis(node: Node<'_>) -> bool {
    let Some((closing, last)) = node.loc_end().zip(node.last_argument()) else {
        return false;
    };
    let line_end = closing.src.line_end(closing.line());
    let rest = closing.src.slice(closing.end_pos(), line_end).strip_ws();
    last.last_line() != closing.line() && !rest.is_empty() && !rest.starts_with('#')
}

fn has_comment_before_arguments<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let (Some(begin), Some(first)) = (node.loc_begin(), node.first_argument()) else {
        return false;
    };
    (begin.line()..first.first_line()).any(|line| cx.is_line_with_comment(line))
}

fn is_legitimate<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    is_in_literal(node)
        || has_ambiguous_arguments(node)
        || is_in_logical_operator(node)
        || is_parent(node, &[Kind::Optarg, Kind::Kwoptarg])
        || is_in_single_line_inheritance(node)
        || (cx.config.truthy("AllowParenthesesInMultilineCall") && node.is_multiline())
        || (cx.config.truthy("AllowParenthesesInChaining") && is_chained_with_parentheses(node))
        || is_assignment_in_condition(node)
        || is_command_assignment_in_expression(node)
        || has_anonymous_rest_argument(node)
        || has_trailing_comma(cx, node)
}

fn outer_parent<'a>(node: Node<'a>) -> Option<Node<'a>> {
    match node.parent() {
        Some(parent) if parent.is_any_block() => parent.parent(),
        parent => parent,
    }
}

fn is_in_literal(node: Node<'_>) -> bool {
    outer_parent(node).is_some_and(|parent| {
        parent.is_any(&[Kind::Pair, Kind::Array, Kind::Irange, Kind::Erange])
            || is_splat(parent)
            || is_ternary_if(parent)
    })
}

fn is_in_logical_operator(node: Node<'_>) -> bool {
    outer_parent(node).is_some_and(|parent| {
        is_logical_operator(parent)
            || is_command_assignment_before_keyword_operator(parent)
            || (parent.is(Kind::Send)
                && parent
                    .arguments()
                    .iter()
                    .any(|argument| is_logical_operator(*argument)))
    })
}

fn is_in_single_line_inheritance(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.is(Kind::Class) && parent.is_single_line())
}

fn has_ambiguous_arguments(node: Node<'_>) -> bool {
    let has_braced_block = node.is_call() && node.block_node().is_some_and(Node::is_braces);
    has_braced_block
        || is_in_argument_with_block(node)
        || is_argument_or_chain(node)
        || is_parent(node, &[Kind::MatchPattern, Kind::MatchPatternP])
        || has_hash_literal_in_arguments(node)
        || has_ambiguous_range(node)
        || node.descendants().any(|descendant| {
            descendant.is(Kind::ForwardedArgs)
                || descendant.is_any_block()
                || is_ambiguous_literal(descendant)
                || is_logical_operator(descendant)
        })
}

fn takes_arguments(node: Node<'_>) -> bool {
    node.is_call() || node.is_any(&[Kind::Super, Kind::Yield])
}

fn is_in_argument_with_block(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.is_any_block())
        .and_then(Node::parent)
        .is_some_and(takes_arguments)
}

fn is_argument_or_chain(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| takes_arguments(parent) && !is_assigned_before(parent, node))
}

fn has_hash_literal_in_arguments(node: Node<'_>) -> bool {
    node.arguments().iter().any(|argument| {
        is_hash_literal(*argument)
            || (argument.is(Kind::Send) && node.descendants().any(is_hash_literal))
    })
}

fn has_ambiguous_range(node: Node<'_>) -> bool {
    let is_open = |argument: Option<Node<'_>>, side: usize| {
        argument.is_some_and(|range| range.kind().is_range() && range.node(side).is_none())
    };
    is_open(node.first_argument(), 0) || is_open(node.last_argument(), 1)
}

fn is_chained_with_parentheses(node: Node<'_>) -> bool {
    node.descendants()
        .next()
        .filter(|previous| previous.is(Kind::Send))
        .is_some_and(|previous| {
            previous.is_parenthesized() || is_chained_with_parentheses(previous)
        })
}

fn is_ambiguous_literal(node: Node<'_>) -> bool {
    is_splat(node)
        || is_ternary_if(node)
        || (node.is(Kind::Regexp) && node.is_slash_literal())
        || is_unary_literal(node)
}

fn is_splat(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Splat, Kind::Kwsplat, Kind::BlockPass])
}

fn is_ternary_if(node: Node<'_>) -> bool {
    node.is(Kind::If) && node.is_ternary()
}

fn is_logical_operator(node: Node<'_>) -> bool {
    node.kind().is_operator_keyword() && node.is_logical_operator()
}

fn is_command_assignment_before_keyword_operator(node: Node<'_>) -> bool {
    node.is_assignment()
        && node
            .ancestors()
            .find(|ancestor| !ancestor.is_assignment())
            .is_some_and(|operator| {
                operator.kind().is_operator_keyword() && operator.is_semantic_operator()
            })
}

fn is_hash_literal(node: Node<'_>) -> bool {
    node.is(Kind::Hash) && node.is_braces()
}

fn is_unary_literal(node: Node<'_>) -> bool {
    (node.kind().is_numeric() && node.source().starts_with(['+', '-']))
        || node
            .parent()
            .is_some_and(|parent| parent.is(Kind::Send) && parent.is_unary_operation())
}

fn is_assigned_before(node: Node<'_>, target: Node<'_>) -> bool {
    node.is_assignment()
        && node
            .loc_operator()
            .is_some_and(|operator| operator.begin_pos() < target.begin_pos())
}

fn is_assignment_in_condition(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_assignment()
            && parent
                .parent()
                .is_some_and(|outer| outer.kind().is_conditional() || outer.is(Kind::When))
    })
}

fn is_command_assignment_in_expression(node: Node<'_>) -> bool {
    let value = assigned_value(node);
    let assignment = outermost_assignment(value);
    !assignment.same(value)
        && (is_in_literal(assignment)
            || is_in_logical_operator(assignment)
            || is_argument_or_chain(assignment)
            || is_parent(
                assignment,
                &[
                    Kind::Optarg,
                    Kind::Kwoptarg,
                    Kind::MatchPattern,
                    Kind::MatchPatternP,
                    Kind::Masgn,
                    Kind::Return,
                    Kind::Next,
                    Kind::Break,
                    Kind::Defined,
                ],
            ))
}

fn assigned_value<'a>(node: Node<'a>) -> Node<'a> {
    node.parent()
        .filter(|parent| parent.is(Kind::Rescue) || node.is_block_literal())
        .unwrap_or(node)
}

fn outermost_assignment<'a>(value: Node<'a>) -> Node<'a> {
    match value.parent() {
        Some(parent)
            if parent.is_assignment()
                && !parent.is(Kind::Masgn)
                && is_assigned_before(parent, value) =>
        {
            outermost_assignment(parent)
        }
        _ => value,
    }
}

fn has_anonymous_rest_argument(node: Node<'_>) -> bool {
    node.arguments().iter().any(|argument| {
        argument.is(Kind::ForwardedRestarg)
            || (argument.is(Kind::Hash)
                && argument
                    .child_nodes()
                    .any(|child| child.is(Kind::ForwardedKwrestarg)))
    })
}

fn has_trailing_comma<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.last_argument()
        .zip(node.loc_end())
        .is_some_and(|(last, end)| {
            let range = last.range().end().join(end.begin());
            cx.tokens_within(range).iter().any(|token| token.is_comma())
        })
}
