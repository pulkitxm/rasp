use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::is_blank;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Const],
    autocorrect: true,
    make: |_| Box::new(SpaceAroundMethodCallOperator),
    ..CopDef::new("Layout/SpaceAroundMethodCallOperator")
};

struct SpaceAroundMethodCallOperator;

fn check_space(cx: &Cx<'_>, begin: usize, end: usize) {
    let space = cx.range(begin, end);
    if begin < end && space.source().chars().all(is_blank) {
        cx.add(
            space,
            "Avoid using spaces around a method call operator.",
            |fix| fix.remove(space),
        );
    }
}

impl<'a> Cop<'a> for SpaceAroundMethodCallOperator {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Const) {
            if let (Some(colons), Some(name)) = (node.loc(LocKey::DoubleColon), node.loc_name()) {
                check_space(cx, colons.end_pos(), name.begin_pos());
            }
            return;
        }
        let Some(dot) = node.loc_dot().filter(|_| !node.is_double_colon()) else {
            return;
        };
        if let Some(receiver) = node.receiver() {
            check_space(cx, receiver.end_pos(), dot.begin_pos());
        }
        if let Some(selector) = node.loc_selector().or_else(|| node.loc_begin()) {
            check_space(cx, dot.end_pos(), selector.begin_pos());
        }
    }
}
