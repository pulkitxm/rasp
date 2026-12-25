use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_regexp;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::MatchWithLvasgn],
    methods: &["match", "=~", "match?"],
    autocorrect: true,
    make: |_| Box::new(EndWith),
    ..CopDef::new("Performance/EndWith")
};

struct EndWith;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = literal_regexp::matched(node, false)?;
    let text = literal_regexp::without_end(cx, found.pattern)?;
    cx.add(
        node,
        "Use `String#end_with?` instead of a regex match anchored to the end of the string.",
        |fix| fix.replace(node, found.replaced("end_with?", text)),
    );
    Some(())
}

impl<'a> Cop<'a> for EndWith {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
