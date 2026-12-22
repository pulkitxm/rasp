use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::InPattern],
    min_ruby: 27,
    autocorrect: true,
    make: |_| Box::new(InPatternThen),
    ..CopDef::new("Style/InPatternThen")
};

struct InPatternThen;

fn alternatives<'a>(pattern: Node<'a>) -> Vec<&'a str> {
    let mut sources = match pattern.node(0) {
        Some(first) if first.is(Kind::MatchAlt) => alternatives(first),
        first => first.map(Node::source).into_iter().collect(),
    };
    sources.extend(pattern.node(1).map(Node::source));
    sources
}

impl<'a> Cop<'a> for InPatternThen {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_multiline() || node.is_then() || node.body().is_none() {
            return;
        }
        let (Some(pattern), Some(begin)) = (node.node(0), node.loc_begin()) else {
            return;
        };
        let source = if pattern.is(Kind::MatchAlt) {
            alternatives(pattern).join(" | ")
        } else {
            pattern.source().to_owned()
        };
        let message = format!("Do not use `in {source};`. Use `in {source} then` instead.");
        cx.add(begin, message, |fix| fix.replace(begin, " then"));
    }
}
