use crate::alignment::align_end;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::end_alignment::*;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Kwbegin],
    autocorrect: true,
    make: |_| Box::new(BeginEndAlignment),
    ..CopDef::new("Layout/BeginEndAlignment")
};

struct BeginEndAlignment;

impl<'a> Cop<'a> for BeginEndAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(begin) = node.loc_begin() else {
            return;
        };
        let line = start_line_range(node);
        check_end_kw_alignment(
            cx,
            node,
            &[("begin", begin), ("start_of_line", line)],
            |fix, style| {
                let target = if style == "begin" { node.range() } else { line };
                align_end(cx, fix, node, Some(target));
            },
        );
    }
}
