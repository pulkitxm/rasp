use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_regexp;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::MatchWithLvasgn],
    methods: &["match", "=~", "!~", "match?", "==="],
    autocorrect: true,
    make: |_| Box::new(StringInclude),
    ..CopDef::new("Performance/StringInclude")
};

struct StringInclude;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = literal_regexp::matched(node, true)?;
    let text = literal_regexp::whole(found.pattern)?;
    let bang = if node.is(Kind::Send) && node.is_method("!~") {
        "!"
    } else {
        ""
    };
    cx.add(
        node,
        format!("Use `{bang}String#include?` instead of a regex match with literal-only pattern."),
        |fix| fix.replace(node, format!("{bang}{}", found.replaced("include?", text))),
    );
    Some(())
}

impl<'a> Cop<'a> for StringInclude {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
