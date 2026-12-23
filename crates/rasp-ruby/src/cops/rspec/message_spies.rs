use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: RUNNERS,
    make: |_| Box::new(MessageSpies),
    ..CopDef::new("RSpec/MessageSpies")
};

struct MessageSpies;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expect = node
        .receiver()
        .filter(|expect| is_own(*expect, &["expect"]))?;
    let source = only_argument(expect)?.source();
    let style = cx.style();
    let message = if style == "receive" {
        "Prefer `receive` for setting message expectations.".to_owned()
    } else {
        format!(
            "Prefer `have_received` for setting message expectations. \
             Setup `{source}` as a spy using `allow` or `instance_spy`."
        )
    };
    let matchers = node
        .each_node()
        .filter(|inner| is_own(*inner, &["receive", "have_received"]));
    for matcher in matchers.take_while(|matcher| !matcher.is_method(style)) {
        cx.offense(matcher.loc_selector()?, message.clone());
    }
    Some(())
}

impl<'a> Cop<'a> for MessageSpies {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
