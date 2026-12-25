use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(UselessMethodDefinition),
    ..CopDef::new("Lint/UselessMethodDefinition")
};

struct UselessMethodDefinition;

fn is_delegating(method: Node<'_>) -> bool {
    let sources = |node: Node<'_>| -> Vec<String> {
        let arguments = node.arguments().into_iter();
        arguments
            .map(|argument| argument.source().to_owned())
            .collect()
    };
    method.body().is_some_and(|body| {
        body.is(Kind::Zsuper) || (body.is(Kind::Super) && sources(body) == sources(method))
    })
}

impl<'a> Cop<'a> for UselessMethodDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let modifier = node.parent().filter(|parent| parent.is(Kind::Send));
        let has_optional = node.arguments().iter().any(|argument| {
            argument.is_any(&[Kind::Restarg, Kind::Optarg, Kind::Kwoptarg, Kind::Kwrestarg])
        });
        if has_optional
            || !modifier.is_none_or(Node::is_non_bare_access_modifier)
            || !is_delegating(node)
        {
            return;
        }
        cx.add(node, "Useless method definition detected.", |fix| {
            fix.remove(modifier.unwrap_or(node));
        });
    }
}
