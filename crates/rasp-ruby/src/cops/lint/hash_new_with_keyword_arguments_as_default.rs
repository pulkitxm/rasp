use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(HashNewWithKeywordArgumentsAsDefault),
    ..CopDef::new("Lint/HashNewWithKeywordArgumentsAsDefault")
};

struct HashNewWithKeywordArgumentsAsDefault;

const MSG: &str = "Use a hash literal instead of keyword arguments.";

fn is_capacity(hash: Node<'_>) -> bool {
    matches!(
        *hash.pairs(),
        [pair] if pair.key().is_some_and(|key| key.is(Kind::Sym) && key.sym(0) == Some("capacity"))
    )
}

impl<'a> Cop<'a> for HashNewWithKeywordArgumentsAsDefault {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_hash = node.receiver().is_some_and(|r| r.is_global_const("Hash"));
        let Some(hash) = node
            .node(2)
            .filter(|hash| is_hash && node.child_count() == 3 && hash.is(Kind::Hash))
            .filter(|hash| !hash.is_braces() && !is_capacity(*hash))
        else {
            return;
        };
        cx.add(hash, MSG, |fix| {
            if node.is_parenthesized() {
                fix.wrap(hash, "{", "}");
            } else if let Some(selector) = node.loc_selector() {
                fix.replace(selector.end().join(hash.range().begin()), "({");
                fix.insert_after(hash, "})");
            }
        });
    }
}
