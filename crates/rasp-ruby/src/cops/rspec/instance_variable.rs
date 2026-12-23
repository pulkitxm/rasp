use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::scope::top_level_groups;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(InstanceVariable),
    ..CopDef::new("RSpec/InstanceVariable")
};

struct InstanceVariable;

fn is_plain_const(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Const) && node.namespace().is_none() && node.short_name() == name
}

fn is_custom_matcher(call: Node<'_>) -> bool {
    let is_defined = call.is_method("define")
        && call.receiver().is_some_and(|matchers| {
            matchers.is(Kind::Const)
                && matchers.short_name() == "Matchers"
                && matchers
                    .namespace()
                    .is_some_and(|rspec| is_plain_const(rspec, "RSpec"))
        });
    (is_defined || is_own(call, &["matcher"]))
        && only_argument(call).is_some_and(|name| name.is(Kind::Sym))
}

fn has_own_variables(block: Node<'_>) -> bool {
    let Some(call) = block
        .send_node()
        .filter(|call| block.is(Kind::Block) && call.is(Kind::Send))
    else {
        return false;
    };
    let is_new_class = call.is_method("new")
        && call
            .receiver()
            .is_some_and(|class| is_plain_const(class, "Class"));
    is_new_class || call.is_method_in(&["class_eval", "module_eval"]) || is_custom_matcher(call)
}

fn check<'a>(cx: &Cx<'a>) {
    let message =
        "Avoid instance variables - use let, a method call, or a local variable (if possible).";
    let only_assigned = cx.config.truthy("AssignmentOnly");
    for group in top_level_groups(cx) {
        let assigned: HashSet<_> = group
            .each_node()
            .filter(|node| node.is(Kind::Ivasgn))
            .filter_map(|node| node.sym(0))
            .collect();
        let mut pending = vec![group];
        while let Some(node) = pending.pop() {
            if has_own_variables(node) {
                continue;
            }
            if node.is(Kind::Ivar) {
                let is_assigned = node.sym(0).is_some_and(|name| assigned.contains(name));
                if is_assigned || !only_assigned {
                    cx.offense(node, message);
                }
            }
            pending.extend(node.child_nodes().rev());
        }
    }
}

impl<'a> Cop<'a> for InstanceVariable {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
