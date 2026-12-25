use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |_| Box::new(DotPosition),
    ..CopDef::new("Layout/DotPosition")
};

struct DotPosition;

fn receiver_end_line(receiver: Node<'_>) -> usize {
    let end_line = |node: Node<'_>| Some(node.loc(LocKey::HeredocEnd)?.line());
    let heredoc = if receiver.is_call() {
        receiver.arguments().into_iter().filter_map(end_line).max()
    } else {
        end_line(receiver)
    };
    heredoc.unwrap_or_else(|| receiver.last_line())
}

fn is_dot_misplaced(receiver: Node<'_>, dot: Range<'_>, line: usize, is_leading: bool) -> bool {
    line != receiver.last_line()
        && line <= receiver_end_line(receiver).max(dot.line()) + 1
        && (dot.line() == line) != is_leading
}

fn removed_range<'a>(cx: &Cx<'a>, dot: Range<'a>) -> Range<'a> {
    if cx.line(dot.line()).strip_ws() == "." {
        by_whole_lines(dot, true)
    } else {
        dot
    }
}

impl<'a> Cop<'a> for DotPosition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let selector = node.loc_selector().or_else(|| node.loc_begin());
        let (Some(dot), Some(receiver), Some(selector)) =
            (node.loc_dot(), node.receiver(), selector)
        else {
            return;
        };
        let is_leading = cx.is_style("leading");
        if dot.is("::") || !is_dot_misplaced(receiver, dot, selector.line(), is_leading) {
            return;
        }
        let name = dot.source();
        let place = if is_leading {
            "next line, together with the method name"
        } else {
            "previous line, together with the method call receiver"
        };
        cx.add(dot, format!("Place the {name} on the {place}."), |fix| {
            let removed = removed_range(cx, dot);
            if is_leading {
                let gap = cx.range(removed.end_pos(), selector.begin_pos());
                fix.replace(removed.join(gap), format!("{}{name}", gap.source()));
            } else {
                let gap = cx.range(receiver.end_pos(), removed.begin_pos());
                fix.replace(gap.join(removed), format!("{name}{}", gap.source()));
            }
        });
    }
}
