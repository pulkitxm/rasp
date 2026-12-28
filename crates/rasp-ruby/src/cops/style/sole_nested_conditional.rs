use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::open_end::has_open_end;
use crate::cops::shared::reparse::is_merge_parsable;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &["Style/NegatedIf", "Style/NegatedUnless"],
    make: |_| Box::new(SoleNestedConditional),
    ..CopDef::new("Style/SoleNestedConditional")
};

struct SoleNestedConditional;

#[derive(Clone, Copy)]
struct Conditional<'a> {
    node: Node<'a>,
    keyword: Range<'a>,
    condition: Node<'a>,
}

impl<'a> Conditional<'a> {
    fn new(node: Node<'a>) -> Option<Self> {
        Some(Self {
            node,
            keyword: node.loc_keyword()?,
            condition: node.condition()?,
        })
    }

    fn chainable(self) -> String {
        let condition = parenthesized_if_needed(self.condition);
        if self.node.is_if() {
            condition
        } else if self.condition.is(Kind::And) && !is_loosely_bound(self.condition) {
            format!("!({condition})")
        } else {
            format!("!{condition}")
        }
    }

    fn make_chainable(self, fix: &mut Corrector<'a>) {
        if self.node.is_unless() {
            fix.replace(self.keyword, "if");
        }
        fix.replace(self.condition, self.chainable());
    }

    fn modifier_range(self) -> Range<'a> {
        let range = self.keyword.with_end(self.condition.end_pos());
        with_surrounding_space(range, Space::BOTH.no_newlines())
    }
}

fn is_condition_assigned(condition: Node<'_>, branch: Node<'_>) -> bool {
    let tested = branch.condition().map_or("", Node::source);
    condition
        .each_node()
        .filter(|node| node.is_assignment())
        .any(|node| node.child(0) == Child::Sym(tested))
}

fn nested_conditional<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    if node.is_ternary() || node.has_else() || node.is_elsif() {
        return None;
    }
    node.if_branch().filter(|branch| {
        let is_modifier = node.is_modifier_form() || branch.is_modifier_form();
        branch.is(Kind::If)
            && !branch.has_else()
            && !branch.is_ternary()
            && !(is_modifier && cx.config.truthy("AllowModifier"))
            && !node
                .condition()
                .is_some_and(|condition| is_condition_assigned(condition, *branch))
    })
}

fn is_command_call(node: Node<'_>) -> bool {
    node.is_call() && node.has_arguments() && !node.is_parenthesized()
}

fn last_clause(node: Node<'_>) -> Node<'_> {
    node.rhs()
        .filter(|_| node.is(Kind::And) && !has_word(node))
        .map_or(node, last_clause)
}

fn has_word(node: Node<'_>) -> bool {
    node.loc_operator()
        .is_some_and(|operator| operator.is("and"))
}

fn is_loosely_bound(node: Node<'_>) -> bool {
    let is_wrapped_alone = node.is(Kind::And) && last_clause(node).is_assignment();
    let is_command = is_command_call(node) && !node.is_operator_method();
    node.is(Kind::MatchWithLvasgn) || (!is_command && !is_wrapped_alone && has_open_end(node))
}

fn is_parentheses_needed(node: Node<'_>) -> bool {
    node.is_assignment()
        || node.is(Kind::Or)
        || (node.is(Kind::And) && node.descendants().any(Node::is_assignment))
        || is_command_call(node)
        || (node.is_call() && node.is_prefix_not())
}

fn parenthesized_if_needed(condition: Node<'_>) -> String {
    let source = condition.source();
    if is_loosely_bound(condition) {
        return format!("({source})");
    }
    if !is_parentheses_needed(condition.send_node().unwrap_or(condition)) {
        return source.to_owned();
    }
    if is_command_call(condition) && !condition.is_operator_method() && !condition.is_assignment() {
        let (selector, argument) = (condition.loc_selector(), condition.first_argument());
        if let Some((selector, argument)) = selector.zip(argument) {
            let method = condition.range().with_end(selector.end_pos()).source();
            let arguments = condition.range().with_begin(argument.begin_pos()).source();
            return format!("{method}({arguments})");
        }
    }
    if condition.is(Kind::And) {
        parenthesized_and(condition)
    } else {
        format!("({source})")
    }
}

fn parenthesized_and(node: Node<'_>) -> String {
    let operator = node.loc_operator().map_or("", |operator| {
        with_surrounding_space(operator, Space::BOTH.all_whitespace()).source()
    });
    format!(
        "{}{operator}{}",
        node.lhs().map_or("", Node::source),
        node.rhs()
            .map_or_else(String::new, parenthesized_and_clause)
    )
}

fn parenthesized_and_clause(node: Node<'_>) -> String {
    if node.is(Kind::And) {
        parenthesized_and(node)
    } else if node.is_assignment() {
        format!("({})", node.source())
    } else {
        node.source().to_owned()
    }
}

fn redundant_end_range<'a>(outer: Range<'a>, inner: Range<'a>) -> Range<'a> {
    if outer.same_line(inner) {
        return inner.begin().join(outer.begin());
    }
    [outer, inner]
        .into_iter()
        .map(|end| by_whole_lines(end, true))
        .find(|line| line.source().strip_ws() == "end")
        .unwrap_or_else(|| with_surrounding_space(inner, Space::RIGHT.no_newlines()))
}

fn merge_blocks<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    outer: Conditional<'a>,
    inner: Conditional<'a>,
) {
    let between = outer
        .condition
        .range()
        .end()
        .with_end(inner.condition.begin_pos());
    fix.replace(between, " && ");
    fix.replace(inner.condition, inner.chainable());
    if let Some((outer, inner)) = outer.node.loc_end().zip(inner.node.loc_end()) {
        fix.remove(redundant_end_range(outer, inner));
    }
    let first_line = inner.condition.first_line();
    let comments: String = cx
        .comments_of(inner.node)
        .into_iter()
        .filter(|comment| comment.line() < first_line)
        .map(|comment| format!("{}\n", comment.text()))
        .collect();
    if !comments.is_empty() {
        fix.insert_before(outer.keyword, comments);
    }
}

fn merge<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, outer: Conditional<'a>, inner: Conditional<'a>) {
    if outer.node.is_modifier_form() {
        inner.make_chainable(fix);
        fix.insert_before(inner.condition, format!("{} && ", outer.chainable()));
        fix.remove(outer.modifier_range());
        return;
    }
    outer.make_chainable(fix);
    if inner.node.is_modifier_form() {
        fix.insert_after(outer.condition, format!(" && {}", inner.chainable()));
        fix.remove(inner.modifier_range());
    } else {
        merge_blocks(cx, fix, outer, inner);
    }
}

impl<'a> Cop<'a> for SoleNestedConditional {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((outer, inner)) = nested_conditional(cx, node)
            .and_then(Conditional::new)
            .and_then(|inner| Some((Conditional::new(node)?, inner)))
        else {
            return;
        };
        let body = inner
            .node
            .if_branch()
            .filter(|_| !node.is_modifier_form() && !inner.node.is_modifier_form());
        if !is_merge_parsable(cx, node, body, |fix| merge(cx, fix, outer, inner)) {
            return;
        }
        let message = format!(
            "Consider merging nested conditions into outer `{}` conditions.",
            node.keyword()
        );
        cx.add(inner.keyword, message, |fix| {
            if !cx.is_ignored_node(node) {
                merge(cx, fix, outer, inner);
                cx.ignore_node(inner.node);
            }
        });
    }
}
