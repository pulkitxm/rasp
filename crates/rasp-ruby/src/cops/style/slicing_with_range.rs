use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]"],
    min_ruby: 26,
    autocorrect: true,
    make: |_| Box::new(SlicingWithRange),
    ..CopDef::new("Style/SlicingWithRange")
};

struct SlicingWithRange;

fn is_int(node: Option<Node<'_>>, value: i128) -> bool {
    node.is_some_and(|node| node.is(Kind::Int) && node.child(0).int() == Some(value))
}

fn is_open_end(range: Node<'_>) -> bool {
    let end = range.node(1);
    end.is_some_and(|end| end.is(Kind::Nil)) || (range.is(Kind::Irange) && is_int(end, -1))
}

fn redundant_part<'a>(cx: &Cx<'a>, range: Node<'a>) -> Option<(Node<'a>, String)> {
    let operator = range.loc_operator()?.source();
    match (range.node(0), range.node(1)) {
        (Some(begin), Some(end)) if is_open_end(range) => {
            Some((end, format!("{}{operator}", begin.source())))
        }
        (Some(begin), Some(end))
            if range.is(Kind::Irange) && cx.ruby >= 27 && begin.is(Kind::Nil) =>
        {
            Some((begin, format!("{operator}{}", end.source())))
        }
        _ => None,
    }
}

impl<'a> Cop<'a> for SlicingWithRange {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let &[range] = arguments.as_slice() else {
            return;
        };
        if !range.kind().is_range() {
            return;
        }
        let dot = node.loc_dot();
        let Some(slice) = dot
            .map(|dot| dot.join(node.range().end()))
            .or_else(|| node.loc_selector())
        else {
            return;
        };
        if is_int(range.node(0), 0) && is_open_end(range) {
            let message = format!("Remove the useless `{}`.", slice.source());
            cx.add(slice, message, |fix| fix.remove(slice));
            return;
        }
        let Some((part, prefer)) = redundant_part(cx, range) else {
            return;
        };
        let message = match dot {
            Some(_) if !node.is_parenthesized() => return,
            Some(_) => format!("Prefer `{prefer}` over `{}`.", range.source()),
            None => format!("Prefer `[{prefer}]` over `{}`.", slice.source()),
        };
        cx.add(slice, message, |fix| fix.remove(part));
    }
}
