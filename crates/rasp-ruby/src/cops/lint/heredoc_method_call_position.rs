use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(HeredocMethodCallPosition),
    ..CopDef::new("Lint/HeredocMethodCallPosition")
};

struct HeredocMethodCallPosition;

const MSG: &str =
    "Put a method call with a HEREDOC receiver on the same line as the HEREDOC opening.";

fn heredoc_receiver(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(Some(node), |node| node.receiver())
        .take_while(|node| node.is_call())
        .filter_map(Node::receiver)
        .find(|receiver| receiver.is_any_str() && receiver.is_heredoc())
}

fn is_on_multiple_lines(node: Node<'_>) -> bool {
    std::iter::successors(Some(node), |node| node.receiver())
        .take_while(|call| call.is_call())
        .any(|call| {
            let arguments = call.arguments();
            call.last_line() != node.last_line()
                || arguments.first().map(|first| first.first_line())
                    != arguments.last().map(|last| last.last_line())
        })
}

fn movable_range<'a>(cx: &Cx<'a>, node: Node<'a>, heredoc_end: usize) -> Option<Range<'a>> {
    if is_on_multiple_lines(node) {
        return None;
    }
    let call = cx.range(heredoc_end, node.end_pos());
    let line = by_whole_lines(node.range().end(), false)
        .source()
        .strip_ws();
    let source = call.source().strip_ws();
    if source == line {
        Some(call)
    } else if line.strip_suffix(',') == Some(source) {
        Some(call.adjust(0, 1))
    } else {
        None
    }
}

impl<'a> Cop<'a> for HeredocMethodCallPosition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(end) = heredoc_receiver(node).and_then(|heredoc| heredoc.loc(LocKey::HeredocEnd))
        else {
            return;
        };
        let end = end.end_pos();
        if end > node.end_pos() {
            return;
        }
        cx.add(cx.range(end + 1, end + 2), MSG, |fix| {
            if let Some(call) = movable_range(cx, node, end) {
                fix.remove(call);
                fix.insert_after(
                    by_whole_lines(node.range().begin(), false),
                    call.source().strip_ws(),
                );
            }
        });
    }
}
