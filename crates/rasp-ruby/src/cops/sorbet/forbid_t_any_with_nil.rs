use super::lost_comments::has_comment_inside;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["any"],
    autocorrect: true,
    make: |_| Box::new(ForbidTAnyWithNil),
    ..CopDef::new("Sorbet/ForbidTAnyWithNil")
};

crate::patterns! {
    UNION = r"(send (const nil? :T) :any $...)";
    NIL_CLASS = r"(const nil? :NilClass)";
}

struct ForbidTAnyWithNil;

fn is_single(kind: Node<'_>) -> bool {
    let is_open_hash = kind.is(Kind::Hash) && kind.loc_begin().is_none();
    !is_open_hash && !kind.is_any(&[Kind::BlockPass, Kind::Splat])
}

impl<'a> Cop<'a> for ForbidTAnyWithNil {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let kinds = UNION.captures(node).map(|found| found[0].nodes());
        let kinds = kinds.unwrap_or_default();
        let is_nil = |kind: &Node<'a>| NIL_CLASS.matches(*kind);
        let others: Vec<_> = kinds.iter().copied().filter(|kind| !is_nil(kind)).collect();
        if others.is_empty() || others.len() == kinds.len() {
            return;
        }
        let message = "Use `T.nilable` instead of `T.any(..., NilClass, ...)`.";
        cx.add(node, message, |fix| {
            if has_comment_inside(cx, node) || !others.iter().all(|kind| is_single(*kind)) {
                return;
            }
            let sources: Vec<_> = others.iter().map(|kind| kind.source()).collect();
            let kind = sources.join(", ");
            if others.len() == 1 {
                fix.replace(node, format!("T.nilable({kind})"));
            } else {
                fix.replace(node, format!("T.nilable(T.any({kind}))"));
            }
        });
    }
}
