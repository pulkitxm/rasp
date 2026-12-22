use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EachWithObject),
    ..CopDef::new("Style/EachWithObject")
};

struct EachWithObject;

fn next_target(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    while let Some(parent) = node.parent() {
        if (parent.is_any_block() || parent.kind().is_loop())
            && parent.body().is_some_and(|body| body.same(node))
        {
            return Some(parent);
        }
        node = parent;
    }
    None
}

fn is_next_changing_accumulator(block: Node<'_>, body: Node<'_>, value: Node<'_>) -> bool {
    body.descendants_of(&[Kind::Next]).any(|jump| {
        !(jump.child_nodes().count() == 1 && jump.node(0) == Some(value))
            && next_target(jump).is_some_and(|target| target.same(block))
    })
}

fn returned_accumulator<'a>(block: Node<'a>, body: Node<'a>) -> Option<Node<'a>> {
    let value = if body.is(Kind::Begin) {
        body.last_child().node()?
    } else {
        body
    };
    (value.is(Kind::Lvar) && !is_next_changing_accumulator(block, body, value)).then_some(value)
}

fn correct_block<'a>(
    fix: &mut crate::rewriter::Corrector<'a>,
    arguments: &[Node<'a>],
    value: Node<'a>,
) {
    fix.swap(arguments[0], arguments[1]);
    let line = by_whole_lines(value, true);
    if line.source().strip_ws() == value.source() {
        fix.remove(line);
    } else {
        fix.remove(value);
    }
}

fn correct_numblock<'a>(fix: &mut crate::rewriter::Corrector<'a>, body: Node<'a>) {
    for variable in body.descendants_of(&[Kind::Lvar]) {
        match variable.source() {
            "_1" => fix.replace(variable, "_2"),
            "_2" => fix.replace(variable, "_1"),
            _ => {}
        }
    }
}

impl<'a> Cop<'a> for EachWithObject {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node.send_node().filter(|send| {
            send.is_call() && send.child_count() == 3 && send.is_method_in(&["inject", "reduce"])
        }) else {
            return;
        };
        let (Some(body), Some(selector)) = (node.node(2), send.loc_selector()) else {
            return;
        };
        if send.first_argument().is_some_and(Node::is_basic_literal) {
            return;
        }
        let Some(value) = returned_accumulator(node, body) else {
            return;
        };
        let arguments = node.arguments();
        let is_candidate = if node.is(Kind::Numblock) {
            node.child(1).int() == Some(2) && value.source() == "_1"
        } else {
            arguments.len() == 2
                && arguments[0].child(0) == value.child(0)
                && !body
                    .descendants()
                    .any(|n| n.is_assignment() && n.sym(0).is_some() && n.sym(0) == value.sym(0))
        };
        if !is_candidate {
            return;
        }
        let message = format!(
            "Use `each_with_object` instead of `{}`.",
            send.method_name()
        );
        cx.add(selector, message, |fix| {
            fix.replace(selector, "each_with_object");
            if node.is(Kind::Numblock) {
                correct_numblock(fix, body);
            } else {
                correct_block(fix, &arguments, value);
            }
        });
    }
}
