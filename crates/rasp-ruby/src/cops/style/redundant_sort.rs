use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["sort", "sort_by"],
    autocorrect: true,
    incompatible: &[
        "Style/TrailingCommaInArguments",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    make: |_| Box::new(RedundantSort),
    ..CopDef::new("Style/RedundantSort")
};

crate::regexes! {
    INDEPENDENT_CODE = r"\A(#|&?\.|[)\]}])";
}

struct RedundantSort;

fn accessor_suggestion(node: Node<'_>) -> Option<&'static str> {
    match (node.method_name(), node.arguments().as_slice()) {
        ("first", []) => Some("min"),
        ("last", []) => Some("max"),
        ("[]" | "at" | "slice", [index]) if index.is(Kind::Int) => match index.child(0).int() {
            Some(0) => Some("min"),
            Some(-1) => Some("max"),
            _ => None,
        },
        _ => None,
    }
}

fn sort_call(receiver: Node<'_>) -> Option<Node<'_>> {
    let call = receiver.send_node().unwrap_or(receiver);
    let is_sort = match (call.method_name(), call.arguments().len()) {
        ("sort", 0) => true,
        ("sort_by", 0) => receiver.is_any_block(),
        ("sort_by", 1) => !receiver.is_any_block(),
        _ => false,
    };
    (call.is_call() && is_sort).then_some(call)
}

fn is_operand(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.kind().is_operator_keyword())
}

fn is_followed_by_separate_code(node: Node<'_>, before: &str) -> bool {
    if is_operand(node) || !before.contains('\n') || before.strip_ws().is_empty() {
        return false;
    }
    let range = node.range();
    let rest = range
        .src
        .slice(range.end_pos(), range.src.line_end(range.last_line()))
        .strip_ws();
    !rest.is_empty() && !INDEPENDENT_CODE.is_match(rest)
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(receiver) = node.receiver().filter(|_| node.is_call()) else {
        return;
    };
    let (Some(suggestion), Some(sort)) = (accessor_suggestion(node), sort_call(receiver)) else {
        return;
    };
    let (Some(selector), Some(accessor)) = (sort.loc_selector(), node.loc_selector()) else {
        cx.abort();
        return;
    };
    let start = node.loc_dot().unwrap_or(accessor);
    let removed = node.range().with_begin(receiver.end_pos());
    let before = removed.with_end(start.begin_pos()).source();
    if is_followed_by_separate_code(node, before) {
        return;
    }
    let sorter = sort.method_name();
    let suffix = sorter.trim_start_matches("sort");
    let accessor = node.range().with_begin(accessor.begin_pos()).source();
    let message = format!("Use `{suggestion}{suffix}` instead of `{sorter}...{accessor}`.");
    let range = selector.with_end(node.end_pos());
    cx.add(range, message, |fix| {
        fix.replace(selector, format!("{suggestion}{suffix}"));
        if before.contains('\n') && before.is_blank() {
            fix.remove(removed);
            return;
        }
        fix.remove(removed.with_begin(start.begin_pos()));
        if let Some(operator) = node
            .parent()
            .filter(|_| is_operand(node))
            .and_then(Node::loc_operator)
        {
            fix.insert_after(receiver, format!(" {}", operator.source()));
            fix.remove(operator);
        }
    });
}

impl<'a> Cop<'a> for RedundantSort {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for ancestor in node.ancestors().take(2) {
            check(cx, ancestor);
        }
    }
}
