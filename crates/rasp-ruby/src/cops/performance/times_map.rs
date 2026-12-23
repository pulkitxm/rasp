use super::sources;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::pattern::Capture;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Block,
        Kind::Numblock,
        Kind::Itblock,
    ],
    methods: &["map", "collect"],
    autocorrect: true,
    make: |_| Box::new(TimesMap),
    ..CopDef::new("Performance/TimesMap")
};

crate::patterns! {
    TIMES = r"{(any_block $(call (call $!nil? :times) {:map :collect}) ...) $(call (call $!nil? :times) {:map :collect} (block_pass ...))}";
}

struct TimesMap;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = TIMES.captures(node)?;
    let mut nodes = found.iter().filter_map(Capture::node);
    let (map, count) = (nodes.next()?, nodes.next()?);
    let is_number = count.is_any(&[Kind::Int, Kind::Float]);
    if !is_number && !map.receiver()?.is_dot() {
        return None;
    }
    let (method, count_text) = (map.method_name(), count.source());
    let only_if = if count.is_literal() {
        String::new()
    } else {
        format!(" only if `{count_text}` is always 0 or more")
    };
    let message = format!(
        "Use `Array.new({count_text})` with a block instead of `.times.{method}`{only_if}."
    );
    cx.add(node, message, |fix| {
        let mut arguments = vec![count];
        arguments.extend(map.arguments());
        fix.replace(map, format!("Array.new({})", sources(&arguments)));
    });
    Some(())
}

impl<'a> Cop<'a> for TimesMap {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
