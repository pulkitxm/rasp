use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::OrAsgn],
    autocorrect: true,
    make: |_| Box::new(MultilineMemoization),
    ..CopDef::new("Style/MultilineMemoization")
};

struct MultilineMemoization;

fn correct_keyword<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, value: Node<'a>) {
    let (Some(begin), Some(end)) = (value.loc_begin(), value.loc_end()) else {
        return;
    };
    let column = value.column();
    if cx.src.char(begin.end_pos()) == Some('\n') {
        fix.replace(begin, "begin");
    } else {
        let indentation = spaces(column + cx.indentation_width());
        fix.replace(begin, format!("begin\n{indentation}"));
    }
    if end.source_line().chars().all(|c| c == ')' || is_space(c)) {
        fix.replace(end, "end");
    } else {
        fix.replace(end, format!("\n{}end", spaces(column)));
    }
}

fn correct_braces<'a>(fix: &mut Corrector<'a>, value: Node<'a>) {
    if let (Some(begin), Some(end)) = (value.loc_begin(), value.loc_end()) {
        fix.replace(begin, "(");
        fix.replace(end, ")");
    }
}

impl<'a> Cop<'a> for MultilineMemoization {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(value) = node.expression().filter(|value| value.is_multiline()) else {
            return;
        };
        if cx.is_style("keyword") {
            if value.is(Kind::Begin) {
                let message = "Wrap multiline memoization blocks in `begin` and `end`.";
                cx.add(node, message, |fix| correct_keyword(cx, fix, value));
            }
        } else if value.is(Kind::Kwbegin)
            && !value
                .child_nodes()
                .any(|child| child.is_any(&[Kind::Rescue, Kind::Ensure]))
        {
            let message = "Wrap multiline memoization blocks in `(` and `)`.";
            cx.add(node, message, |fix| correct_braces(fix, value));
        }
    }
}
