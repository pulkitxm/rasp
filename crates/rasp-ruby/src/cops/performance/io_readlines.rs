use super::{ENUMERABLE_METHODS, is_result_used, sources};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(IoReadlines),
    ..CopDef::new("Performance/IoReadlines")
};

crate::patterns! {
    ON_CLASS = r"(send $(send (const nil? {:IO :File}) :readlines ...) _)";
    ON_INSTANCE = r"(send $(send ${nil? !const} :readlines ...) _ ...)";
}

struct IoReadlines;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !node.is_method_in(ENUMERABLE_METHODS) {
        return None;
    }
    let found = ON_CLASS
        .captures(node)
        .or_else(|| ON_INSTANCE.captures(node))?;
    let read = found[0].node()?;
    let is_corrected = found
        .get(1)
        .is_some_and(|receiver| receiver.node().is_some());
    let method = node.method_name();
    let is_each = method == "each";
    let better = if is_each {
        "each_line".to_owned()
    } else {
        format!("each_line.{method}")
    };
    let start = read.loc_selector()?;
    cx.add(
        start.with_end(node.loc_selector()?.end_pos()),
        format!("Use `{better}` instead of `readlines.{method}`."),
        |fix| {
            let dot = node.loc_dot().map(Range::begin_pos);
            let end = if is_each { Some(node.end_pos()) } else { dot };
            let changes_result = cx.keeps_code() && is_each && is_result_used(node);
            if let Some(end) = end.filter(|_| is_corrected && !changes_result) {
                let arguments = read.arguments();
                let text = if arguments.is_empty() {
                    "each_line".to_owned()
                } else {
                    format!("each_line({})", sources(&arguments))
                };
                fix.replace(start.with_end(end), text);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for IoReadlines {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
