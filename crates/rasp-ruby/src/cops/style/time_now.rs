use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["new"],
    autocorrect: true,
    make: |_| Box::new(TimeNow),
    ..CopDef::new("Style/TimeNow")
};

struct TimeNow;

impl<'a> Cop<'a> for TimeNow {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_time = node.receiver().is_some_and(|n| n.is_global_const("Time"));
        if let Some(selector) = node
            .loc_selector()
            .filter(|_| is_time && !node.has_arguments())
        {
            let message = "Prefer `Time.now` over `Time.new` to retrieve the current time.";
            cx.add(node, message, |fix| {
                fix.replace(selector.join(node.range().end()), "now");
            });
        }
    }
}
