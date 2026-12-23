use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::local_names::can_reorder;
use crate::cops::shared::statement_modifier::{
    is_acceptable_line, is_single_line_as_modifier, needs_parentheses, to_modifier_form,
};
use crate::file::Comment;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, spaces, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/Next",
        "Style/SoleNestedConditional",
    ],
    make: |_| Box::new(IfUnlessModifier),
    ..CopDef::new("Style/IfUnlessModifier")
};

struct IfUnlessModifier;

fn is_undefined_argument(node: Node<'_>, defined: Node<'_>) -> bool {
    defined
        .first_argument()
        .is_some_and(|argument| match argument.kind() {
            Kind::Send => true,
            Kind::Lvar => !node
                .left_siblings()
                .filter_map(|sibling| sibling.node())
                .any(|sibling| sibling.is(Kind::Lvasgn) && sibling.sym(0) == argument.sym(0)),
            _ => false,
        })
}

fn is_ignored(node: Node<'_>) -> bool {
    node.body()
        .is_some_and(|body| body.is_any_def() && body.is_endless())
        || node.ancestor_of(&[Kind::Dstr]).is_some()
        || node.condition().is_some_and(|condition| {
            condition.each_node().any(|child| {
                child.kind().is_any_match_pattern()
                    || (child.is(Kind::Defined) && is_undefined_argument(node, child))
            })
        })
}

fn message<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<String> {
    let keyword = node.keyword();
    let has_named_capture = || {
        node.condition()
            .is_some_and(|condition| condition.is(Kind::MatchWithLvasgn))
    };
    if !is_non_eligible(node) && is_single_line_as_modifier(cx, node) && !has_named_capture() {
        let advice = if needs_parentheses(node) {
            "Wrap the expression in parentheses to keep the current behavior, as it is part of a larger expression."
        } else {
            "Another good alternative is the usage of control flow `&&`/`||`."
        };
        return Some(format!(
            "Favor modifier `{keyword}` usage when having a single-line body. {advice}"
        ));
    }
    let is_too_long = node.is_modifier_form()
        && node.is_single_line()
        && !is_acceptable_line(cx, node.first_line())
        && !has_following_statement(node);
    is_too_long.then(|| format!("Modifier form of `{keyword}` makes the line too long."))
}

fn is_non_eligible(node: Node<'_>) -> bool {
    node.is_ternary()
        || node.is_elsif()
        || node.has_else()
        || node.is_chained()
        || node.is_nested_conditional()
        || is_multiline_inside_collection(node)
}

fn has_following_statement(node: Node<'_>) -> bool {
    std::iter::once(node)
        .chain(node.ancestors())
        .find(|current| {
            current
                .parent()
                .is_some_and(|parent| parent.is(Kind::Begin))
        })
        .and_then(|statement| statement.right_sibling().node())
        .is_some_and(|sibling| sibling.first_line() == node.last_line())
}

fn containing_collection(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    let outer = if parent.is(Kind::Begin) {
        parent.parent()?
    } else {
        parent
    };
    match outer.kind() {
        Kind::Array | Kind::Send | Kind::Csend | Kind::And | Kind::Or => Some(outer),
        Kind::Pair => outer.parent(),
        _ => None,
    }
}

fn is_multiline_inside_collection(node: Node<'_>) -> bool {
    !node.is_modifier_form()
        && containing_collection(node).is_some_and(|collection| {
            collection
                .child_nodes()
                .any(|child| is_sibling_sharing_line(child, node))
        })
}

fn is_sibling_sharing_line<'a>(child: Node<'a>, node: Node<'a>) -> bool {
    let value = if child.is(Kind::Pair) {
        child.value()
    } else {
        Some(child)
    };
    let inner = value.and_then(|value| {
        if value.is(Kind::Begin) {
            value.node(0)
        } else {
            Some(value)
        }
    });
    let is_end_on =
        |ending: Node<'a>, line: usize| ending.loc_end().is_some_and(|end| end.line() == line);
    inner.is_some_and(|inner| {
        inner.is(Kind::If)
            && !inner.is_ternary()
            && (is_end_on(node, inner.first_line()) || is_end_on(inner, node.first_line()))
    })
}

fn is_modifier_on_same_line(node: Node<'_>) -> bool {
    containing_collection(node).is_some_and(|collection| {
        collection.descendants().any(|sibling| {
            sibling.is(Kind::If)
                && sibling != node
                && sibling.is_modifier_form()
                && sibling.first_line() == node.first_line()
        })
    })
}

fn heredoc_ranges(node: Node<'_>) -> Vec<Range<'_>> {
    let ranges: Vec<_> = node
        .each_node()
        .filter_map(|child| {
            let body = child.loc(LocKey::HeredocBody)?;
            let end = child.loc(LocKey::HeredocEnd)?;
            Some(by_whole_lines(body.join(end), false))
        })
        .collect();
    ranges
        .iter()
        .copied()
        .filter(|range| {
            !ranges
                .iter()
                .any(|other| other != range && other.contains(*range))
        })
        .collect()
}

fn normal_form(node: Node<'_>) -> String {
    let indentation = spaces(node.column());
    let source = |part: Option<Node<'_>>| {
        let heredocs = part.map(heredoc_ranges).unwrap_or_default();
        std::iter::once(part.map_or("", Node::source).to_owned())
            .chain(heredocs.into_iter().map(|range| range.source().to_owned()))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "{} {}\n{indentation}  {}\n{indentation}end",
        node.keyword(),
        source(node.condition()),
        source(node.body())
    )
}

fn overlong_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Comment<'a>> {
    let comment = cx.comment_at_line(node.first_line())?;
    let max = cx.max_line_length()?;
    let length = cx.line(node.first_line()).char_len();
    let without_comment = length.saturating_sub(comment.range.size());
    (without_comment..=length).contains(&max).then_some(comment)
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    if !node.is_modifier_form() {
        fix.replace(node, to_modifier_form(cx, node));
        return;
    }
    if let Some(comment) = overlong_comment(cx, node) {
        fix.remove(with_surrounding_space(comment, Space::LEFT));
        let form = format!(
            "{}\n{}{} {} {}",
            comment.text(),
            spaces(node.column()),
            node.body().map_or("", Node::source),
            node.keyword(),
            node.condition().map_or("", Node::source)
        );
        fix.replace(node, form);
        return;
    }
    for range in heredoc_ranges(node) {
        fix.remove(by_whole_lines(range, true));
    }
    fix.replace(node, normal_form(node));
}

impl<'a> Cop<'a> for IfUnlessModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_ignored(node) {
            return;
        }
        let Some((message, keyword)) = message(cx, node).zip(node.loc_keyword()) else {
            return;
        };
        let is_sharing_line = is_modifier_on_same_line(node);
        let is_in_operator = containing_collection(node)
            .is_some_and(|collection| collection.kind().is_operator_keyword());
        if is_sharing_line && is_in_operator && node.is_modifier_form() {
            return;
        }
        cx.add(keyword, message, |fix| {
            let order = if node.is_modifier_form() {
                (node.body(), node.condition())
            } else {
                (node.condition(), node.body())
            };
            let is_kept = cx.keeps_code() && !can_reorder(node, order.0, order.1);
            if !cx.is_part_of_ignored_node(node) && !is_sharing_line && !is_kept {
                correct(cx, fix, node);
                cx.ignore_node(node);
            }
        });
    }
}
