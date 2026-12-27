use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(InstanceSpy),
    ..CopDef::new("RSpec/InstanceSpy")
};

struct InstanceSpy;

fn null_double(node: Node<'_>) -> Option<(&str, Node<'_>)> {
    let null = node
        .expression()
        .filter(|value| node.is(Kind::Lvasgn) && value.is(Kind::Send))?;
    let double = null
        .receiver()
        .filter(|double| is_own(*double, &["instance_double"]))?;
    let is_null = null.is_method("as_null_object") && !null.has_arguments();
    is_null.then_some((node.sym(0)?, double))
}

fn checked_spy(node: Node<'_>) -> Option<&str> {
    let expect = node
        .receiver()
        .filter(|expect| is_own(*expect, &["expect"]))?;
    let spy = only_argument(expect).filter(|spy| spy.is(Kind::Lvar))?;
    let matcher = node
        .first_argument()
        .filter(|_| node.is(Kind::Send) && node.is_method("to"))?;
    is_own(matcher, &["have_received"]).then(|| spy.sym(0))?
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !Language::of(cx).is_example(node) {
        return None;
    }
    let checked: HashSet<_> = node.each_node().filter_map(checked_spy).collect();
    if checked.is_empty() {
        return None;
    }
    for (name, double) in node.each_node().filter_map(null_double) {
        let null = double.parent()?;
        if checked.contains(name) {
            let message = "Use `instance_spy` when you check your double with `have_received`.";
            let (selector, dot) = (double.loc_selector()?, null.loc_dot()?);
            let end = null.loc_selector()?.end_pos();
            cx.add(double, message, |fix| {
                fix.replace(selector, "instance_spy");
                fix.remove(dot.with_end(end));
            });
        }
    }
    Some(())
}

impl<'a> Cop<'a> for InstanceSpy {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
