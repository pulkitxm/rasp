use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{ends_with_stub, has_heredoc, has_stub};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(Yield),
    ..CopDef::new("RSpec/Yield")
};

struct Yield;

fn is_call_of(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Send)
        && node.is_method("call")
        && node
            .receiver()
            .is_some_and(|block| block.is(Kind::Lvar) && block.sym(0) == Some(name))
}

fn as_yield(call: Node<'_>) -> String {
    let arguments: Vec<_> = call.arguments().into_iter().map(Node::source).collect();
    if arguments.is_empty() {
        ".and_yield".to_owned()
    } else {
        format!(".and_yield({})", arguments.join(", "))
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let stub = node.send_node().filter(|call| has_stub(*call))?;
    let parameter = match node.arguments()[..] {
        [parameter] if parameter.is(Kind::Blockarg) => parameter.sym(0)?,
        _ => return None,
    };
    let body = node.body()?;
    let calls: Vec<_> = if body.is(Kind::Begin) {
        body.child_nodes().collect()
    } else {
        vec![body]
    };
    if !calls.iter().all(|call| is_call_of(*call, parameter)) {
        return None;
    }
    let range = node.loc_begin()?.with_end(node.loc_end()?.end_pos());
    cx.add(range, "Use `.and_yield`.", |fix| {
        if ends_with_stub(stub) && !has_heredoc(body) {
            let yields: String = calls.into_iter().map(as_yield).collect();
            fix.replace(with_surrounding_space(range, Space::LEFT), yields);
        }
    });
    Some(())
}

impl<'a> Cop<'a> for Yield {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
