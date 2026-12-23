use super::is_result_used;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::pattern::Capture;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["flatten", "flatten!"],
    autocorrect: true,
    make: |_| Box::new(FlatMap),
    ..CopDef::new("Performance/FlatMap")
};

crate::patterns! {
    CANDIDATE = r"(call {$(block (call _ {:collect :map}) ...) $(call _ {:collect :map} (block_pass _))} ...)";
}

struct FlatMap;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let map = CANDIDATE.captures(node)?.iter().find_map(Capture::node)?;
    let send = map.send_node().unwrap_or(map);
    let level = node.first_argument().map(|level| level.child(0));
    let level = level.filter(|level| !level.is_none());
    let is_whole = level.is_none();
    if is_whole && !cx.config.truthy("EnabledForFlattenWithoutParams")
        || level.is_some_and(|level| level.int() != Some(1))
    {
        return None;
    }
    let selector = send.loc_selector()?;
    let warning = if is_whole {
        " Beware, `flat_map` only flattens 1 level and `flatten` can be used to flatten multiple levels."
    } else {
        ""
    };
    let message = format!(
        "Use `flat_map` instead of `{}...{}`.{warning}",
        send.method_name(),
        node.method_name()
    );
    cx.add(selector.with_end(node.end_pos()), message, |fix| {
        let may_be_nil = node.is_bang_method() && is_result_used(node);
        let may_stop = map.each_node().any(|part| part.is(Kind::Break));
        if !is_whole && !(cx.keeps_code() && (may_be_nil || may_stop)) {
            fix.remove(cx.range(map.end_pos(), node.end_pos()));
            fix.replace(selector, "flat_map");
        }
    });
    Some(())
}

impl<'a> Cop<'a> for FlatMap {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
