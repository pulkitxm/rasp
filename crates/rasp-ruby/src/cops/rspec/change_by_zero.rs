use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_int, is_own, only_argument, range_from_dot};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["by"],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ChangeByZero),
    ..CopDef::new("RSpec/ChangeByZero")
};

struct ChangeByZero;

const CHANGES: &[&str] = &["change", "a_block_changing", "changing"];

fn is_attribute_call(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.receiver().is_some() && !node.has_arguments()
}

fn change_of(node: Node<'_>) -> Option<Node<'_>> {
    let receiver = node.receiver()?;
    if is_own(receiver, CHANGES) {
        return Some(receiver);
    }
    let call = receiver.send_node().filter(|call| is_own(*call, CHANGES))?;
    let is_simple = receiver.is(Kind::Block)
        && !call.has_arguments()
        && receiver.arguments().is_empty()
        && receiver.body().is_some_and(is_attribute_call);
    is_simple.then_some(call)
}

fn is_followed_by_operator(parent: Node<'_>, node: Node<'_>) -> bool {
    parent.is_method_in(&["&", "|"]) && parent.receiver().is_some_and(|first| first.same(node))
}

fn correct_compound<'a>(
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    change: Node<'a>,
    negated: &str,
) -> Option<()> {
    let parent = node.parent()?;
    let range = range_from_dot(node)?;
    let selector = change.loc_selector()?;
    let changing = node.receiver()?;
    let operator = parent.method_name();
    let is_first_operand = is_followed_by_operator(parent, node);
    if change.first_line() == range.line() {
        if !is_first_operand {
            fix.replace(selector, negated);
            fix.remove(range);
        }
        return Some(());
    }
    let lines = by_whole_lines(range, true);
    let rest = range.src.slice(range.end_pos(), lines.end_pos()).trim();
    let is_alone = rest.is_empty() || (is_first_operand && rest == operator);
    if range.begins_its_line() && is_alone {
        fix.replace(selector, negated);
        if is_first_operand {
            fix.insert_after(changing, format!(" {rest}"));
        }
        fix.remove(lines);
    }
    Some(())
}

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>, change: Node<'a>) -> Option<()> {
    let parent = node.parent().filter(|parent| parent.is_method("to"))?;
    let range = range_from_dot(node)?;
    fix.replace(parent.loc_selector()?, "not_to");
    fix.replace(change.loc_selector()?, "change");
    fix.remove(range);
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    only_argument(node).filter(|count| is_int(*count, 0))?;
    let change = change_of(node)?;
    let parent = node.parent().filter(|parent| parent.is(Kind::Send))?;
    let method = change.method_name();
    if parent.is_method_in(&["and", "or", "&", "|"]) {
        let negated = cx.config.str("NegatedMatcher");
        let preferred =
            negated.map_or_else(|| "negated matchers".to_owned(), |name| format!("`{name}`"));
        let message =
            format!("Prefer {preferred} with compound expectations over `{method}.by(0)`.");
        cx.add(node, message, |fix| {
            if let Some(negated) = negated {
                correct_compound(fix, node, change, negated);
            }
        });
    } else {
        let message = format!("Prefer `not_to change` over `to {method}.by(0)`.");
        cx.add(node, message, |fix| {
            correct(fix, node, change);
        });
    }
    Some(())
}

impl<'a> Cop<'a> for ChangeByZero {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
