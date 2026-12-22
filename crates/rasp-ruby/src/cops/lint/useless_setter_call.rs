use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(UselessSetterCall),
    ..CopDef::new("Lint/UselessSetterCall")
};

struct UselessSetterCall;

#[derive(Default)]
struct LocalObjects<'a>(HashMap<&'a str, bool>);

fn is_variable_assignment(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Lvasgn, Kind::Ivasgn, Kind::Cvasgn, Kind::Gvasgn])
}

fn is_constructor(node: Node<'_>) -> bool {
    node.is_literal() || (node.is(Kind::Send) && node.is_method("new"))
}

impl<'a> LocalObjects<'a> {
    fn set(&mut self, target: Node<'a>, value: Option<Node<'a>>) {
        let is_local = value.is_none_or(|value| {
            if value.kind().is_variable() {
                let name = value.sym(0).unwrap_or_default();
                self.0.get(name).copied().unwrap_or(false)
            } else {
                is_constructor(value)
            }
        });
        if let Some(name) = target.sym(0) {
            self.0.insert(name, is_local);
        }
    }

    fn scan(&mut self, node: Node<'a>) {
        let lhs = node.lhs().filter(|lhs| is_variable_assignment(*lhs));
        match (node.kind(), lhs) {
            (Kind::Masgn, _) => {
                let rhs = node.rhs();
                let values = rhs.filter(|rhs| rhs.is(Kind::Array));
                let targets = node.lhs().into_iter().flat_map(Node::child_nodes);
                for (index, target) in targets.enumerate() {
                    if is_variable_assignment(target) {
                        self.set(target, values.and_then(|values| values.node(index)));
                    }
                }
                return;
            }
            (Kind::OrAsgn | Kind::AndAsgn, Some(lhs)) => return self.set(lhs, node.rhs()),
            (Kind::OpAsgn, Some(lhs)) => return self.set(lhs, None),
            _ if is_variable_assignment(node) && node.rhs().is_some() => {
                self.set(node, node.rhs());
            }
            _ => {}
        }
        for child in node.child_nodes() {
            self.scan(child);
        }
    }
}

impl<'a> Cop<'a> for UselessSetterCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body().filter(|_| !node.is_void_context()) else {
            return;
        };
        let last = if body.is(Kind::Begin) {
            body.last_child().node()
        } else {
            Some(body)
        };
        let Some(call) = last.filter(|n| n.is(Kind::Send) && n.is_setter_method()) else {
            return;
        };
        let Some(name) = call
            .receiver()
            .filter(|receiver| receiver.is(Kind::Lvar))
            .and_then(Node::loc_name)
        else {
            return;
        };
        let variable = name.source();
        let mut locals = LocalObjects::default();
        locals.scan(body);
        if locals.0.get(variable) != Some(&true) {
            return;
        }
        let message = format!("Useless setter call to local variable `{variable}`.");
        cx.add(name, message, |fix| {
            let indentation = spaces(call.column());
            fix.insert_after(call, format!("\n{indentation}{variable}"));
        });
    }
}
