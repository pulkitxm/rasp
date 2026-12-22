use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["/"],
    autocorrect: true,
    make: |_| Box::new(FloatDivision),
    ..CopDef::new("Style/FloatDivision")
};

struct FloatDivision;

fn is_to_f(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.receiver().is_some()
        && node.is_method("to_f")
}

fn is_regexp_last_match(node: Node<'_>) -> bool {
    node.is(Kind::NthRef)
        || (node.is(Kind::Send)
            && node.child_count() == 3
            && node.is_method("last_match")
            && node.receiver().is_some_and(|r| r.is_global_const("Regexp"))
            && node.first_argument().is_some_and(|arg| arg.is(Kind::Int)))
}

fn has_comment_in<'a>(cx: &Cx<'a>, range: Range<'a>) -> bool {
    cx.comments_in_lines(range.line(), range.last_line())
        .iter()
        .any(|comment| range.contains(comment.range))
}

fn has_comment_before_to_f<'a>(cx: &Cx<'a>, operand: Node<'a>) -> bool {
    is_to_f(operand)
        && operand
            .receiver()
            .zip(operand.loc_selector())
            .is_some_and(|(receiver, selector)| {
                has_comment_in(cx, receiver.range().end().join(selector.begin()))
            })
}

fn add_to_f<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    if !(node.is(Kind::Send) && node.is_method("to_f")) {
        fix.insert_after(node, ".to_f");
    }
}

fn remove_to_f<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    if let (Some(receiver), Some(selector)) = (node.receiver(), node.loc_selector()) {
        fix.remove(receiver.range().end().join(selector.end()));
    }
}

fn correct_to_fdiv<'a>(fix: &mut Corrector<'a>, left: Node<'a>, right: Node<'a>) {
    if is_to_f(left) {
        remove_to_f(fix, left);
    }
    let is_parenthesized = right.is(Kind::Begin);
    fix.replace(
        left.range().end().join(right.range().begin()),
        if is_parenthesized { ".fdiv" } else { ".fdiv(" },
    );
    if is_to_f(right) {
        remove_to_f(fix, right);
    }
    if !is_parenthesized {
        fix.insert_after(right, ")");
    }
}

impl<'a> Cop<'a> for FloatDivision {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(left), Some(right), 3) =
            (node.receiver(), node.first_argument(), node.child_count())
        else {
            return;
        };
        if [left, right]
            .iter()
            .any(|n| n.receiver().is_some_and(is_regexp_last_match))
        {
            return;
        }
        let (is_offense, losing, message) = match cx.style() {
            "left_coerce" => (
                is_to_f(right),
                vec![right],
                "Prefer using `.to_f` on the left side.",
            ),
            "right_coerce" => (
                is_to_f(left),
                vec![left],
                "Prefer using `.to_f` on the right side.",
            ),
            "single_coerce" => (
                is_to_f(left) && is_to_f(right),
                vec![right],
                "Prefer using `.to_f` on one side only.",
            ),
            _ => (
                is_to_f(left) || is_to_f(right),
                vec![left, right],
                "Prefer using `fdiv` for float divisions.",
            ),
        };
        let is_fdiv = cx.is_style("fdiv");
        if !is_offense
            || (is_fdiv && has_comment_in(cx, left.range().end().join(right.range().begin())))
            || losing.iter().any(|n| has_comment_before_to_f(cx, *n))
        {
            return;
        }
        cx.add(node, message, |fix| match cx.style() {
            "fdiv" => correct_to_fdiv(fix, left, right),
            "right_coerce" => {
                remove_to_f(fix, left);
                add_to_f(fix, right);
            }
            _ => {
                add_to_f(fix, left);
                remove_to_f(fix, right);
            }
        });
    }
}
