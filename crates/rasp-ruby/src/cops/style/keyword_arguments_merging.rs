use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Kwsplat],
    autocorrect: true,
    make: |_| Box::new(KeywordArgumentsMerging),
    ..CopDef::new("Style/KeywordArgumentsMerging")
};

struct KeywordArgumentsMerging;

fn merge_call<'a>(call: Node<'a>) -> Option<Node<'a>> {
    let options = call.last_argument().filter(|_| call.is(Kind::Send))?;
    let splat = options.node(0).filter(|_| options.is(Kind::Hash))?;
    splat
        .node(0)
        .filter(|merge| splat.is(Kind::Kwsplat) && merge.is(Kind::Send) && merge.is_method("merge"))
}

fn keyword_source(argument: Node<'_>) -> String {
    match contents_range(argument) {
        Some(contents) if argument.is(Kind::Hash) => contents.source().to_owned(),
        _ if argument.is(Kind::Hash) => argument.source().to_owned(),
        _ => format!("**{}", argument.source()),
    }
}

impl<'a> Cop<'a> for KeywordArgumentsMerging {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(merge) = node.parent().and_then(Node::parent).and_then(merge_call) else {
            return;
        };
        let others = merge.arguments();
        if others.iter().any(|other| other.is(Kind::BlockPass)) {
            return;
        }
        let message = "Provide additional arguments directly rather than using `merge`.";
        cx.add(merge, message, |fix| {
            let Some(hash) = merge.receiver() else {
                cx.abort();
                return;
            };
            let others: Vec<_> = others.iter().map(|other| keyword_source(*other)).collect();
            fix.replace(node, format!("**{}, {}", hash.source(), others.join(", ")));
        });
    }
}
